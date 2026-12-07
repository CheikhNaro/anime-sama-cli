# -*- coding: utf-8 -*-
"""Helpers API : client HTTP, catalogue en cache et recherche."""

from __future__ import annotations

import json
import os
import time
from typing import Any

from . import constants

_CACHE_VERSION = 1


def get_client():
    from anime_sama_api.utils import make_async_client

    return make_async_client()


def _catalogue_to_dict(catalogue: Any) -> dict[str, Any]:
    return {
        "url": getattr(catalogue, "url", ""),
        "name": getattr(catalogue, "name", ""),
        "alternative_names": list(getattr(catalogue, "alternative_names", []) or []),
        "genres": list(getattr(catalogue, "genres", []) or []),
        "categories": sorted(getattr(catalogue, "categories", set()) or set()),
        "languages": sorted(getattr(catalogue, "languages", set()) or set()),
        "image_url": getattr(catalogue, "image_url", "") or "",
    }


def _catalogue_from_dict(data: dict[str, Any], client: Any) -> Any:
    from anime_sama_api import Catalogue

    return Catalogue(
        url=str(data.get("url", "")),
        name=str(data.get("name", "")),
        alternative_names=list(data.get("alternative_names") or []),
        genres=list(data.get("genres") or []),
        categories=set(data.get("categories") or []),
        languages=set(data.get("languages") or []),
        image_url=str(data.get("image_url", "")),
        client=client,
    )


def load_cached_catalogues() -> list[Any] | None:
    """Charge le catalogue mis en cache s'il est encore frais."""
    path = constants.CATALOGUE_CACHE_FILE
    try:
        if not path.is_file():
            return None
        if time.time() - path.stat().st_mtime > constants.CATALOGUE_CACHE_MAX_AGE:
            return None
        with open(path, "r", encoding="utf-8") as file:
            data = json.load(file)
        if data.get("version") != _CACHE_VERSION:
            return None
        entries = data.get("catalogues") or []
        if not entries:
            return None
        client = get_client()
        return [_catalogue_from_dict(entry, client) for entry in entries]
    except (OSError, ValueError, TypeError):
        return None


def save_cached_catalogues(catalogues: list[Any]) -> None:
    """Enregistre le catalogue pour un affichage instantané au prochain lancement."""
    try:
        constants.CACHE_DIR.mkdir(parents=True, exist_ok=True)
        payload = {
            "version": _CACHE_VERSION,
            "saved_at": int(time.time()),
            "catalogues": [_catalogue_to_dict(catalogue) for catalogue in catalogues],
        }
        temp_path = constants.CATALOGUE_CACHE_FILE.with_suffix(".tmp")
        with open(temp_path, "w", encoding="utf-8") as file:
            json.dump(payload, file, ensure_ascii=False)
        os.replace(temp_path, constants.CATALOGUE_CACHE_FILE)
    except OSError:
        pass


async def get_catalogues(query: str = "", force: bool = False):
    from anime_sama_api import AnimeSama

    query = (query or "").strip()
    if query:
        return await search_catalogues(query)

    if not force:
        cached = load_cached_catalogues()
        if cached:
            return cached

    client = get_client()
    api = AnimeSama(constants.SITE_URL, client=client)
    catalogues = await api.all_catalogues()
    if catalogues:
        save_cached_catalogues(catalogues)
    return catalogues


async def search_catalogues(query: str):
    from anime_sama_api import AnimeSama

    query = (query or "").strip()
    if not query:
        return await get_catalogues()

    client = get_client()
    api = AnimeSama(constants.SITE_URL, client=client)
    return await api.search(query)


async def get_catalogue_for_planning_entry(anime_name: str):
    """
    Récupère les infos réelles d'un animé depuis le site (page catalogue)
    à partir de son nom (ex. "Jujutsu Kaisen" -> https://anime-sama.to/catalogue/jujutsu-kaisen/).
    Utilisé pour afficher la preview du planning comme celle du catalogue.
    Retourne un objet catalogue (avec name, url, image_url, genres, categories) ou None.
    """
    if not (anime_name or "").strip():
        return None
    try:
        catalogues = await search_catalogues((anime_name or "").strip())
        return catalogues[0] if catalogues else None
    except Exception:
        return None
