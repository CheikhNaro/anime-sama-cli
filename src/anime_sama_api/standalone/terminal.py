# -*- coding: utf-8 -*-
"""Affichage terminal : clear_screen, ASCII art, buffer, lecture de touches."""

from __future__ import annotations

import sys
from pathlib import Path

from .constants import BOLD, CYAN, DIM, MAGENTA, MUTED, RESET, __version__


def clear_screen() -> None:
    """Efface le terminal avant d'afficher un menu."""
    sys.stdout.write("\033[2J\033[H")
    sys.stdout.flush()


def _active_profile_badge() -> str:
    """Retourne un badge discret 'PLAYER · LANG' si la config existe."""
    try:
        from . import config

        cfg = config.load_config()
        if cfg:
            player = (cfg.get("player") or "MPV").strip().upper()
            lang = (cfg.get("language") or "VOSTFR").strip().upper()
            return f"{player} · {lang}"
    except Exception:
        pass
    return "anime-sama.to"


def print_ascii_art() -> None:
    """Affiche une barre d'en-tête épurée inspirée de Solus."""
    width = 58
    left_plain = f"✦ ANIME-SAMA  v{__version__}"
    right_plain = _active_profile_badge()
    gap = max(2, width - 4 - len(left_plain) - len(right_plain))

    top = f"  {MUTED}╭{'─' * width}╮{RESET}"
    mid = (
        f"  {MUTED}│{RESET}  "
        f"{BOLD}{MAGENTA}✦{RESET} {BOLD}{CYAN}ANIME-SAMA{RESET} {DIM}v{__version__}{RESET}"
        f"{' ' * gap}"
        f"{DIM}{right_plain}{RESET}"
        f"  {MUTED}│{RESET}"
    )
    bot = f"  {MUTED}╰{'─' * width}╯{RESET}"
    print(top)
    print(mid)
    print(bot)
    print()


def switch_to_alternate_buffer() -> None:
    """Passe en buffer alterné."""
    sys.stdout.write("\033[?1049h")
    sys.stdout.flush()


def switch_from_alternate_buffer() -> None:
    """Revient au buffer normal."""
    sys.stdout.write("\033[?1049l")
    sys.stdout.flush()


def get_downloads_path() -> Path:
    """Dossier Téléchargements de l'utilisateur."""
    from .constants import DOWNLOADS_DIR_NAME
    home = Path.home()
    for name in (DOWNLOADS_DIR_NAME, "Downloads", "Téléchargements"):
        p = home / name
        if p.is_dir():
            return p
    try:
        from platformdirs import user_downloads_dir
        return Path(user_downloads_dir())
    except ImportError:
        return home / "Downloads"


def read_key() -> str:
    """Lit une touche : caractère en minuscule, ou 'up', 'down', 'left', 'right', 'enter', 'backspace', 'esc'."""
    try:
        import select
        import termios
        import tty
        fd = sys.stdin.fileno()
        old = termios.tcgetattr(fd)
        try:
            tty.setraw(fd)
            ch = sys.stdin.read(1)
            if ch == "\x1b":
                ready, _, _ = select.select([fd], [], [], 0.05)
                if not ready:
                    return "esc"
                n = sys.stdin.read(1)
                if n in ("[", "O"):
                    ready2, _, _ = select.select([fd], [], [], 0.05)
                    if not ready2:
                        return "esc"
                    code = sys.stdin.read(1)
                    if code == "A":
                        return "up"
                    if code == "B":
                        return "down"
                    if code == "C":
                        return "right"
                    if code == "D":
                        return "left"
                return "esc"
            if ch in ("\r", "\n"):
                return "enter"
            if ch in ("\x7f", "\x08"):
                return "backspace"
            return ch.lower() if ch else ""
        finally:
            termios.tcsetattr(fd, termios.TCSADRAIN, old)
    except (ImportError, OSError):
        try:
            line = input("Votre choix : ").strip().lower()
            return line[0] if line else ""
        except (EOFError, IndexError):
            return ""


def die(msg: str, code: int = 1) -> None:
    """Affiche un message d'erreur et quitte."""
    from .constants import RED
    print(RED + "✗ " + msg + RESET, file=sys.stderr)
    sys.exit(code)
