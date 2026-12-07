# -*- coding: utf-8 -*-
"""Pont NDJSON (stdin/stdout) entre l'interface Rust Ratatui et le backend anime-sama-api."""

from __future__ import annotations

import asyncio
import hashlib
import json
import os
import re
import sys
import urllib.request
from datetime import datetime
from pathlib import Path
from typing import Any

from . import anilist
from . import api_helpers
from . import config
from . import constants
from . import download_utils
from . import fzf_utils
from . import history
from . import menus
from . import playback


def _write_response(payload: dict[str, Any]) -> None:
    sys.stdout.write(json.dumps(payload, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def _download_cover_sync(image_url: str) -> str:
    """Télécharge la cover en cache et retourne son chemin local (ou '')."""
    if not image_url or not image_url.startswith("http"):
        return ""
    try:
        from anime_sama_api.utils import USER_AGENT

        constants.COVER_CACHE_DIR.mkdir(parents=True, exist_ok=True)
        key = hashlib.sha256(image_url.encode()).hexdigest()[:16]
        cached = constants.COVER_CACHE_DIR / f"{key}.raw"
        if not cached.is_file():
            req = urllib.request.Request(image_url, headers={"User-Agent": USER_AGENT})
            with urllib.request.urlopen(req, timeout=8) as resp:
                cached.write_bytes(resp.read())
        return str(cached) if cached.is_file() else ""
    except Exception:
        return ""


def _build_player_cmd(embed_url: str, player: str) -> list[str]:
    """Résout le flux via yt-dlp et construit la commande mpv/vlc."""
    play_url = playback.resolve_stream_url(embed_url) or embed_url
    ua = "Mozilla/5.0 (X11; Linux x86_64; rv:134.0) Gecko/20100101 Firefox/134.0"
    if "sibnet" in play_url or "sibnet" in embed_url:
        referer = "https://video.sibnet.ru/"
    elif "vidmoly" in play_url or "vidmoly" in embed_url:
        referer = "https://vidmoly.net/"
    else:
        referer = "https://anime-sama.to/"

    if player.upper() == "MPV":
        cmd = ["mpv", play_url, "--fullscreen", f"--referrer={referer}", f"--user-agent={ua}"]
        if play_url == embed_url and (
            "vidmoly" in embed_url or "sibnet" in embed_url or "embed" in embed_url.lower()
        ):
            cmd.insert(-1, "--ytdl-format=best")
        return cmd
    return [
        "vlc",
        play_url,
        "--fullscreen",
        "--no-one-instance",
        "--no-qt-system-tray",
        f"--http-referrer={referer}",
        f"--http-user-agent={ua}",
    ]


class BridgeState:
    """État en mémoire pour éviter de re-télécharger saisons/épisodes inutilement."""

    def __init__(self) -> None:
        self.client = api_helpers.get_client()
        self.catalogues_by_url: dict[str, Any] = {}
        self.seasons_by_url: dict[str, Any] = {}
        self.episodes_by_season: dict[str, list[Any]] = {}

    async def handle(self, req: dict[str, Any]) -> dict[str, Any]:
        req_id = req.get("id")
        cmd = req.get("cmd", "")
        try:
            data = await self._dispatch(cmd, req)
            return {"id": req_id, "ok": True, "data": data}
        except Exception as exc:
            return {"id": req_id, "ok": False, "error": str(exc)}

    async def _dispatch(self, cmd: str, req: dict[str, Any]) -> Any:
        if cmd == "init":
            cfg = config.load_config() or {"player": "MPV", "language": "VOSTFR"}
            if not config.load_config():
                config.save_config(cfg["player"], cfg["language"])
            return {
                "version": constants.__version__,
                "player": cfg.get("player", "MPV").upper(),
                "language": cfg.get("language", "VOSTFR").upper(),
            }

        if cmd == "set_config":
            player = str(req.get("player", "MPV")).strip().upper()
            language = str(req.get("language", "VOSTFR")).strip().upper()
            config.save_config(player, language)
            return {"player": player, "language": language}

        if cmd == "catalogues":
            force = bool(req.get("force", False))
            catalogues = await api_helpers.get_catalogues(force=force)
            watchable = [
                c
                for c in catalogues
                if "Anime" in (getattr(c, "categories", set()) or set())
                or "Film" in (getattr(c, "categories", set()) or set())
            ]
            items = watchable or catalogues
            items = sorted(items, key=lambda c: (getattr(c, "name", "") or "").casefold())
            out = []
            for c in items:
                url = getattr(c, "url", "") or ""
                self.catalogues_by_url[url] = c
                out.append(
                    {
                        "url": url,
                        "name": (getattr(c, "name", "") or "").strip(),
                        "categories": sorted(getattr(c, "categories", set()) or set()),
                        "languages": sorted(getattr(c, "languages", set()) or set()),
                        "image_url": fzf_utils.full_cover_url(c)
                        if getattr(c, "image_url", None)
                        else "",
                    }
                )
            return {"items": out}

        if cmd == "anime_info":
            page_url = str(req.get("url", "")).strip()
            image_url = str(req.get("image_url", "")).strip()
            info = await asyncio.to_thread(fzf_utils._load_page_info_cached, page_url)
            cover_path = await asyncio.to_thread(_download_cover_sync, image_url)
            return {
                "url": page_url,
                "synopsis": info.get("synopsis", ""),
                "genre": info.get("genre", ""),
                "type": info.get("type", ""),
                "cover_path": cover_path,
            }

        if cmd == "seasons":
            from anime_sama_api import Catalogue

            url = str(req.get("url", "")).strip()
            name = str(req.get("name", "")).strip()
            cat = self.catalogues_by_url.get(url) or Catalogue(
                url=url, name=name, client=self.client
            )
            seasons = await cat.seasons()
            out = []
            for s in seasons:
                self.seasons_by_url[s.url] = s
                out.append(
                    {
                        "url": s.url,
                        "name": s.name,
                        "serie_name": s.serie_name,
                    }
                )
            return {"items": out}

        if cmd == "episodes":
            from anime_sama_api.season import Season

            season_url = str(req.get("url", "")).strip()
            season_name = str(req.get("name", "")).strip()
            serie_name = str(req.get("serie_name", "")).strip()
            season = self.seasons_by_url.get(season_url) or Season(
                url=season_url, name=season_name, serie_name=serie_name, client=self.client
            )
            episodes = await season.episodes()
            self.episodes_by_season[season_url] = episodes
            return {
                "items": [
                    {
                        "index": i,
                        "name": (ep.name or f"Episode {i + 1}").strip(),
                        "languages": sorted(
                            {lang for lang in ep.languages.availables.keys()}
                        ),
                    }
                    for i, ep in enumerate(episodes)
                ]
            }

        if cmd == "play":
            from anime_sama_api.season import Season

            season_url = str(req.get("season_url", "")).strip()
            season_name = str(req.get("season_name", "")).strip()
            serie_name = str(req.get("serie_name", "")).strip()
            season_index = int(req.get("season_index", 0))
            ep_index = int(req.get("ep_index", 0))
            player = str(req.get("player", "MPV")).strip()
            lang = str(req.get("lang", "VOSTFR")).strip().upper()

            episodes = self.episodes_by_season.get(season_url)
            if episodes is None:
                season = self.seasons_by_url.get(season_url) or Season(
                    url=season_url,
                    name=season_name,
                    serie_name=serie_name,
                    client=self.client,
                )
                episodes = await season.episodes()
                self.episodes_by_season[season_url] = episodes

            if not episodes or ep_index < 0 or ep_index >= len(episodes):
                raise RuntimeError("Épisode introuvable.")

            ep = episodes[ep_index]
            prefer = [lang] if lang in ("VF", "VOSTFR", "VJSTFR", "VASTFR", "VCN", "VKR", "VQC") else ["VOSTFR", "VF"]
            best = await asyncio.to_thread(ep.best, prefer)
            if not best:
                best = await asyncio.to_thread(ep.best, ["VOSTFR", "VF"])
            if not best:
                best = await asyncio.to_thread(
                    lambda: next(ep.consume_player(["VOSTFR", "VF", "VJSTFR"]), None)
                )
            if not best:
                raise RuntimeError("Aucun lecteur disponible pour cet épisode.")

            cmd_list = await asyncio.to_thread(_build_player_cmd, best, player)
            if serie_name:
                history.add_to_history(serie_name, season_index + 1, ep_index + 1)
            return {"cmd": cmd_list}

        if cmd == "download":
            from anime_sama_api import Catalogue
            from anime_sama_api.season import Season

            serie_url = str(req.get("serie_url", "")).strip()
            serie_name = str(req.get("serie_name", "")).strip()
            season_url = str(req.get("season_url", "")).strip()
            season_name = str(req.get("season_name", "")).strip()
            ep_indices = [int(i) for i in (req.get("ep_indices") or [])]
            lang = str(req.get("lang", "VOSTFR")).strip().upper()

            cat = self.catalogues_by_url.get(serie_url) or Catalogue(
                url=serie_url, name=serie_name, client=self.client
            )
            episodes = self.episodes_by_season.get(season_url)
            if episodes is None:
                season = self.seasons_by_url.get(season_url) or Season(
                    url=season_url,
                    name=season_name,
                    serie_name=serie_name,
                    client=self.client,
                )
                episodes = await season.episodes()
                self.episodes_by_season[season_url] = episodes

            selected = [episodes[i] for i in ep_indices if 0 <= i < len(episodes)]
            if not selected:
                raise RuntimeError("Aucun épisode sélectionné.")

            prefer = [lang] if lang in ("VF", "VOSTFR") else ["VOSTFR"]
            base_path = download_utils.download_folder_anime(cat, season_name)
            base_path.mkdir(parents=True, exist_ok=True)
            await asyncio.to_thread(
                download_utils.download_episodes,
                selected,
                cat,
                base_path,
                "{episode}",
                prefer,
                len(selected) > 1,
            )
            return {"path": str(base_path), "count": len(selected)}

        if cmd == "planning":
            from anime_sama_api import AnimeSama

            api = AnimeSama(constants.SITE_URL, client=self.client)
            days = await api.planning()
            catalogues = await api_helpers.get_catalogues()
            slug_to_cat: dict[str, Any] = {}
            name_to_cat: dict[str, Any] = {}
            for c in catalogues:
                slug = (c.url or "").rstrip("/").split("/")[-1]
                if slug:
                    slug_to_cat[slug] = c
                key = " ".join((c.name or "").casefold().split())
                if key:
                    name_to_cat.setdefault(key, c)

            day_order = ("Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche")
            day_rank = {d: i for i, d in enumerate(day_order)}
            sorted_days = sorted(days, key=lambda d: day_rank.get(d.day_name.strip(), 99))
            now = datetime.now()
            base = constants.SITE_URL.rstrip("/")

            out_days = []
            for day in sorted_days:
                entries_out = []
                for entry in day.entries:
                    m_s = re.search(r"saison-?(\d+)", entry.url or "", re.IGNORECASE)
                    season_label = f"Saison {m_s.group(1)}" if m_s else "Saison 1"
                    time_str = (entry.time or "").strip()
                    available = False
                    if not (time_str and (re.search(r"retardé", time_str, re.IGNORECASE) or time_str == "?")):
                        if day.date and "/" in day.date:
                            try:
                                a, b = (int(x) for x in day.date.strip().split("/")[:2])
                                day_num, month = (b, a) if b > 12 else (a, b)
                                hour, minute = 0, 0
                                tm = re.match(r"(\d{1,2})h(\d{2})", time_str, re.IGNORECASE)
                                if tm:
                                    hour, minute = int(tm.group(1)), int(tm.group(2))
                                available = datetime(now.year, month, day_num, hour, minute) <= now
                            except Exception:
                                available = False

                    slug = menus.slug_from_planning_url(entry.url)
                    title_key = " ".join((entry.title or "").casefold().split())
                    cat = name_to_cat.get(title_key) or slug_to_cat.get(slug)
                    page_url = (
                        getattr(cat, "url", None)
                        or (f"{base}/catalogue/{slug}" if slug else entry.url)
                    )
                    image_url = (
                        fzf_utils.full_cover_url(cat)
                        if cat and getattr(cat, "image_url", None)
                        else ""
                    )
                    entries_out.append(
                        {
                            "title": (entry.title or "").strip(),
                            "time": time_str,
                            "lang": entry.lang,
                            "url": entry.url,
                            "season_label": season_label,
                            "available": available,
                            "page_url": page_url,
                            "image_url": image_url,
                        }
                    )
                out_days.append(
                    {
                        "day_name": day.day_name.strip(),
                        "date": day.date,
                        "entries": entries_out,
                    }
                )
            return {"days": out_days}

        if cmd == "planning_play":
            from anime_sama_api.season import Season

            entry_url = str(req.get("url", "")).strip()
            title = str(req.get("title", "")).strip()
            lang = str(req.get("lang", "VOSTFR")).strip().upper()
            player = str(req.get("player", "MPV")).strip()

            u = entry_url.rstrip("/")
            parts = u.split("/")
            if parts and parts[-1].lower() in ("vostfr", "vf", "vj", "va", "vcn", "vkr", "vqc"):
                u = "/".join(parts[:-1])
            season_base = u + "/" if u else entry_url
            season = Season(season_base, serie_name=title, client=self.client)
            episodes = await season.episodes()
            if not episodes:
                raise RuntimeError("Aucun épisode disponible pour cette sortie.")
            self.episodes_by_season[season_base] = episodes
            ep_index = len(episodes) - 1
            ep = episodes[ep_index]
            prefer = [lang] if lang in ("VF", "VOSTFR", "VJSTFR", "VASTFR", "VCN", "VKR", "VQC") else ["VOSTFR", "VF"]
            best = await asyncio.to_thread(ep.best, prefer)
            if not best:
                best = await asyncio.to_thread(ep.best, ["VOSTFR", "VF"])
            if not best:
                best = await asyncio.to_thread(
                    lambda: next(ep.consume_player(["VOSTFR", "VF", "VJSTFR"]), None)
                )
            if not best:
                raise RuntimeError("Aucun lecteur disponible.")
            cmd_list = await asyncio.to_thread(_build_player_cmd, best, player)
            if title:
                history.add_to_history(title, 1, ep_index + 1)
            return {
                "cmd": cmd_list,
                "season_url": season_base,
                "season_name": season.name,
                "serie_name": title,
                "ep_index": ep_index,
                "episodes": [
                    {
                        "index": i,
                        "name": (e.name or f"Episode {i + 1}").strip(),
                        "languages": sorted({l for l in e.languages.availables.keys()}),
                    }
                    for i, e in enumerate(episodes)
                ],
            }

        if cmd == "history":
            return {
                "local": history.load_history()[:100],
                "anilist": anilist.load_anilist_history()[:100],
            }

        if cmd == "anilist_push":
            ok, msg = await asyncio.to_thread(anilist.push_local_to_anilist)
            return {"ok": ok, "message": msg}

        raise RuntimeError(f"Commande inconnue: {cmd}")


async def main_loop() -> None:
    state = BridgeState()
    loop = asyncio.get_running_loop()
    reader = asyncio.StreamReader()
    protocol = asyncio.StreamReaderProtocol(reader)
    await loop.connect_read_pipe(lambda: protocol, sys.stdin)

    tasks: set[asyncio.Task[None]] = set()

    async def _process(req: dict[str, Any]) -> None:
        resp = await state.handle(req)
        _write_response(resp)

    while True:
        line_bytes = await reader.readline()
        if not line_bytes:
            break
        line = line_bytes.decode("utf-8", errors="replace").strip()
        if not line:
            continue
        try:
            req = json.loads(line)
        except json.JSONDecodeError:
            continue
        t = asyncio.create_task(_process(req))
        tasks.add(t)
        t.add_done_callback(tasks.discard)

    if tasks:
        await asyncio.gather(*tasks, return_exceptions=True)


if __name__ == "__main__":
    os.environ.setdefault("PYTHONUNBUFFERED", "1")
    asyncio.run(main_loop())
