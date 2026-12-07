# -*- coding: utf-8 -*-
"""Constantes partagées par le CLI standalone."""

from __future__ import annotations

import os
from pathlib import Path

# Couleurs ANSI (thème inspiré de Solus — Anime Violet)
RED = "\033[38;2;255;85;85m"
GREEN = "\033[38;2;80;250;123m"
YELLOW = "\033[38;2;251;191;36m"
BLUE = "\033[38;2;139;233;253m"
MAGENTA = "\033[38;2;255;121;198m"
CYAN = "\033[38;2;189;147;249m"
WHITE = "\033[97m"
DIM = "\033[38;2;165;150;190m"
MUTED = "\033[38;2;75;58;100m"
RESET = "\033[0m"
BOLD = "\033[1m"

SITE_URL = "https://anime-sama.to/"
CONFIG_DIR = Path(
    os.environ.get("XDG_CONFIG_HOME", os.path.expanduser("~/.config"))
) / "anime-sama-cli"
CONFIG_FILE = CONFIG_DIR / "config.json"
HISTORY_FILE = CONFIG_DIR / "history.json"
ANILIST_AUTH_FILE = CONFIG_DIR / "anilist_auth.json"
ANILIST_HISTORY_FILE = CONFIG_DIR / "anilist_history.json"
ANILIST_GRAPHQL_URL = "https://graphql.anilist.co"
ANILIST_OAUTH_URL = "https://anilist.co/api/v2/oauth/authorize?client_id=20148&response_type=token"
ANIME_SAMA_API_CONFIG_DIR = Path(
    os.environ.get("XDG_CONFIG_HOME", os.path.expanduser("~/.config"))
) / "anime-sama_api"
ANIME_SAMA_API_CONFIG_FILE = ANIME_SAMA_API_CONFIG_DIR / "config.toml"
DOWNLOADS_DIR_NAME = "Téléchargements"
__version__ = "2.0.4"

FZF_MIN_VERSION = (0, 53, 0)
CACHE_DIR = Path(
    os.environ.get("XDG_CACHE_HOME", os.path.expanduser("~/.cache"))
) / "anime-sama-cli"
CATALOGUE_CACHE_FILE = CACHE_DIR / "catalogue.json"
CATALOGUE_CACHE_MAX_AGE = 6 * 60 * 60  # 6 heures
COVER_CACHE_DIR = CACHE_DIR / "covers"
# Hauteur max des covers (redimensionnement ImageMagick/fzf), en pixels.
# Un renforcement de netteté (UnsharpMask / -unsharp) est appliqué après redimensionnement.
# Pour un upscale IA optionnel (hors app) : Real-ESRGAN, waifu2x, ou Upscayl.
COVER_MAX_HEIGHT = 200

# Chemin du script principal (pour la preview fzf), défini au lancement
PREVIEW_SCRIPT_PATH: str | None = None
