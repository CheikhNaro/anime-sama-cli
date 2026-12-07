# -*- coding: utf-8 -*-
"""Résolution des liens vidéo « lien:<id> » du nouveau Anime-Sama.

Depuis novembre 2026, les pages de saison ne contiennent plus les URLs des
lecteurs mais des références ``lien:123``. L'URL réelle est fournie par
``/api/lien.php`` avec le jeton ``epsJeton`` présent sur la page de la saison.
"""

from __future__ import annotations

import re

import httpx

from .utils import USER_AGENT

_TOKEN_RE = re.compile(r'epsJeton\s*=\s*"([^"]+)"')
_CACHE: dict[tuple[str, str], str] = {}


def _site_url(page_url: str) -> str:
    if page_url.startswith(("http://", "https://")):
        return "/".join(page_url.split("/")[:3])
    return "https://anime-sama.to"


def _headers(page_url: str) -> dict[str, str]:
    return {
        "User-Agent": USER_AGENT,
        "Accept": "application/json, text/plain, */*",
        "Referer": page_url or "https://anime-sama.to/",
        "X-Requested-With": "XMLHttpRequest",
    }


def _fetch_token(page_url: str) -> str:
    if not page_url:
        return ""
    response = httpx.get(
        page_url,
        headers={"User-Agent": USER_AGENT},
        timeout=20,
        follow_redirects=True,
    )
    response.raise_for_status()
    match = _TOKEN_RE.search(response.text)
    return match.group(1) if match else ""


def _request(token: str, link_id: str, page_url: str) -> str:
    response = httpx.get(
        f"{_site_url(page_url)}/api/lien.php",
        params={"j": token, "l": link_id},
        headers=_headers(page_url),
        timeout=20,
        follow_redirects=True,
    )
    response.raise_for_status()
    data = response.json()
    if not isinstance(data, dict):
        return ""
    url = data.get("u")
    if isinstance(url, str) and url.startswith(("http://", "https://")):
        return url
    error = data.get("erreur")
    return error if isinstance(error, str) else ""


def resolve_lien(player: str, token: str = "", page_url: str = "") -> str:
    """Transforme ``lien:123`` en URL de lecteur. Laisse les URLs intactes."""
    if not isinstance(player, str):
        return ""
    player = player.strip()
    if not player.startswith("lien:"):
        return player

    link_id = player[5:].strip()
    if not link_id:
        return ""

    key = (token, link_id)
    cached = _CACHE.get(key)
    if cached:
        return cached

    current_token = token
    if not current_token and page_url:
        try:
            current_token = _fetch_token(page_url)
        except httpx.HTTPError:
            current_token = ""
        if current_token:
            key = (current_token, link_id)
            cached = _CACHE.get(key)
            if cached:
                return cached

    for attempt in range(2):
        try:
            value = _request(current_token, link_id, page_url)
        except (httpx.HTTPError, ValueError):
            break

        if value.startswith(("http://", "https://")):
            _CACHE[key] = value
            return value

        # Jeton expiré (page ouverte depuis plus de 24 h) : on le renouvelle.
        if value == "expire" and attempt == 0 and page_url:
            try:
                new_token = _fetch_token(page_url)
            except httpx.HTTPError:
                new_token = ""
            if new_token and new_token != current_token:
                current_token = new_token
                key = (current_token, link_id)
                cached = _CACHE.get(key)
                if cached:
                    return cached
                continue
        break

    return ""
