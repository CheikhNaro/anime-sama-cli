import re
from collections.abc import Callable, Generator, Iterable, Sequence
from itertools import zip_longest
from typing import Any, TypeVar, cast, get_args

import httpx

T = TypeVar("T")

# Anime-Sama bloque parfois les clients sans User-Agent de navigateur.
USER_AGENT = (
    "Mozilla/5.0 (X11; Linux x86_64; rv:134.0) Gecko/20100101 Firefox/134.0"
)
DEFAULT_TIMEOUT = httpx.Timeout(30.0, connect=20.0, read=30.0)


def make_async_client(**kwargs: Any) -> httpx.AsyncClient:
    """Client HTTP robuste pour toutes les requêtes vers Anime-Sama.

    Le délai par défaut de httpx (5 s) est trop court : le premier appel DNS
    peut dépasser ce délai et faisait échouer catalogue/recherche/planning.
    """
    kwargs.setdefault("timeout", DEFAULT_TIMEOUT)
    kwargs.setdefault("follow_redirects", True)
    kwargs.setdefault(
        "limits", httpx.Limits(max_connections=10, max_keepalive_connections=10)
    )
    headers = dict(kwargs.pop("headers", {}) or {})
    headers.setdefault("User-Agent", USER_AGENT)
    headers.setdefault("Accept-Language", "fr-FR,fr;q=0.9,en;q=0.8")
    return httpx.AsyncClient(headers=headers, **kwargs)


# By Mike Müller (https://stackoverflow.com/a/38059462)
def zip_varlen(
    *iterables: Sequence[Iterable[T]], sentinel: object = object()
) -> list[list[T]]:
    return cast(
        list[list[T]],
        [
            [entry for entry in iterable if entry is not sentinel]
            for iterable in zip_longest(*iterables, fillvalue=sentinel)
        ],
    )


def split_and_strip(string: str, delimiters: Iterable[str] | str) -> list[str]:
    if isinstance(delimiters, str):
        return [part.strip() for part in string.split(delimiters)]

    string_list = [string]
    for delimiter in delimiters:
        string_list = sum((part.split(delimiter) for part in string_list), [])
    return [part.strip() for part in string_list]


def remove_some_js_comments(string: str) -> str:
    string = re.sub(r"\/\*[\W\w]*?\*\/", "", string)  # Remove /* ... */
    return re.sub(r"<!--[\W\w]*?-->", "", string)  # Remove <!-- ... -->


# TODO: this callback_when_false is curse, should be remove
def is_Literal(
    value: Any, Lit: Any, callback_when_false: Callable[[Any], None] = lambda _: None
) -> bool:
    if value in get_args(Lit):
        return True
    callback_when_false(value)
    return False

# def is_Literal(value: Any, Lit: Any) -> bool:
#     return value in get_args(Lit)


def filter_literal(
    iterable: Iterable[Any],
    Lit: T,
    callback_when_false: Callable[[Any], None] = lambda _: None,
) -> Generator[T]:
    return (value for value in iterable if is_Literal(value, Lit, callback_when_false))

# def filter_literal(iterable: Iterable[Any], Lit: T) -> Generator[T, None, None]:
#     return (value for value in iterable if is_Literal(value, Lit))