import asyncio
import re
from ast import literal_eval
from dataclasses import dataclass, replace
from functools import reduce
from typing import Any, cast, get_args

from httpx import AsyncClient

from .episode import Episode, Languages, Players
from .langs import FlagId, Lang, LangId, flagid2lang, lang2ids
from .utils import (
    make_async_client,
    remove_some_js_comments,
    split_and_strip,
    zip_varlen,
)


@dataclass
class SeasonLangPage:
    lang_id: LangId
    html: str = ""
    episodes_js: str = ""
    token: str = ""
    page_url: str = ""


class Season:
    def __init__(
        self,
        url: str,
        name: str = "",
        serie_name: str = "",
        client: AsyncClient | None = None,
    ) -> None:
        self.url = url
        self.site_url = "/".join(url.split("/")[:3]) + "/"

        self.name = name or url.split("/")[-2]
        self.serie_name = serie_name or url.split("/")[-3]

        self.client = client or make_async_client()

    def _base_url(self) -> str:
        """URL de la saison sans segment de langue (ex. .../saison1/)."""
        base = self.url.rstrip("/") + "/"
        return re.sub(
            r"/(?:va|vcn|vf1?|vf2|vj|vkr|vqc|vostfr)/$", "/", base, flags=re.I
        )

    async def get_all_pages(self) -> list[SeasonLangPage]:
        async def process_page(lang_id: LangId) -> SeasonLangPage:
            page_url = self._base_url() + lang_id + "/"
            try:
                response = await self.client.get(page_url)
                if response.is_error:
                    return SeasonLangPage(lang_id=lang_id)

                html = response.text

                # Nouveau format (novembre 2026) : les épisodes et le jeton sont
                # directement dans la page, plus de fichier episodes.js.
                if re.search(r"\bvar\s+eps1\s*=", html):
                    token_match = re.search(
                        r'epsJeton\s*=\s*"([^"]+)"', html
                    )
                    return SeasonLangPage(
                        lang_id=lang_id,
                        html=html,
                        episodes_js=html,
                        token=token_match.group(1) if token_match else "",
                        page_url=page_url,
                    )

                # Ancien format : fichier episodes.js séparé.
                match_url = re.search(r"episodes\.js\?filever=\d+", html)
                if not match_url:
                    return SeasonLangPage(lang_id=lang_id)

                episodes_js = await self.client.get(
                    page_url + match_url.group(0), headers={"Referer": page_url}
                )
                if episodes_js.is_error:
                    return SeasonLangPage(lang_id=lang_id)

                return SeasonLangPage(
                    lang_id=lang_id,
                    html=html,
                    episodes_js=episodes_js.text,
                    page_url=page_url,
                )
            except Exception:
                # Une langue indisponible ne doit pas faire échouer toute la saison.
                return SeasonLangPage(lang_id=lang_id)

        pages = await asyncio.gather(
            *(process_page(lang_id) for lang_id in get_args(LangId))
        )
        pages_dict = {page.lang_id: page for page in pages}
        if pages_dict["vostfr"].html:
            flag_id_vo = self._get_vo_language(pages_dict["vostfr"].html)

            if flag_id_vo:
                for lang_id in lang2ids[flag_id_vo]:
                    if not pages_dict[lang_id].html:
                        pages_dict[lang_id] = replace(pages_dict["vostfr"])  # replace=copy
                        pages_dict[lang_id].lang_id = lang_id
                        break

        return [value for value in pages_dict.values() if value.html]

    @staticmethod
    def _get_vo_language(html: str) -> Lang | None:
        """Langue d'origine d'une page vostfr (une page VO sans doublage japonais utilise son propre drapeau)."""
        # Nouveau sélecteur : <a class="ct-langue ct-langue-active"><span>VOSTFR</span></a>
        active = re.search(
            r'ct-langue-active[^>]*>[\s\S]{0,300}?<span>\s*([A-ZÇÉ]+)\s*</span>', html
        )
        if active:
            label = active.group(1).upper()
            if label != "VOSTFR" and label in get_args(Lang):
                return cast(Lang, label)
            return None

        # Ancien format : <img src=".../flag_jp.png"><p>VO</p>
        without_comments = remove_some_js_comments(html)
        matches = re.findall(
            r'src=".+flag_(.+?)\.png".*?[\n\t]*<p.*?>VO</p>',
            without_comments,
        )
        if matches and matches[0] != "jp":
            return flagid2lang.get(cast(FlagId, matches[0]))

        return None

    # TODO: Refactor
    def _get_players_from(self, page: SeasonLangPage) -> list[Players]:
        players_list = re.findall(
            r"eps(\d+) ?= ?\[([\W\w]+?)\]", remove_some_js_comments(page.episodes_js)
        )
        players_list = sorted(players_list, key=lambda item: int(item[0]))

        # Ancien format : 'url' — nouveau format (11/2026) : "lien:123".
        players_list_links = (
            [
                link
                for link in re.findall(r"""['"]([^'"]+)['"]""", player)
                if link.strip()
            ]
            for _, player in players_list
        )

        return [
            Players(players, token=page.token, page_url=page.page_url)
            for players in zip_varlen(*players_list_links)
        ]

    def _get_episodes_names(
        self, page: SeasonLangPage, number_of_episodes: int, number_of_episodes_max: int
    ) -> list[str]:
        functions_matches = re.findall(
            r"resetListe\(\); *[\n\r]+\t*(.*?)}",
            remove_some_js_comments(page.html),
            re.DOTALL,
        )

        def padding(n: int) -> str:
            return " " * (len(str(number_of_episodes_max)) - len(str(n)))

        if not functions_matches:
            # Page sans appels creerListe/finirListe : numérotation standard.
            return [
                f"Episode {n}{padding(n)}"
                for n in range(1, number_of_episodes + 1)
            ]

        functions = functions_matches[-1]
        functions_list = split_and_strip(functions, (";", "\n"))[:-1]

        def episode_name_range(*args) -> list[str]:
            return [f"Episode {n}{padding(n)}" for n in range(*args)]

        episodes_name: list[str] = []
        for function in functions_list:
            if function.startswith("//"):
                continue

            call_start = function.find("(")
            function, args_sting = function[:call_start], function[call_start + 1 : -1]
            if args_sting:
                # Warning literal_eval: Can crash
                args = literal_eval(node_or_string=args_sting + ",")
            else:
                args = ()

            match function:
                case "":
                    continue
                case "creerListe":
                    if len(args) < 2:
                        # Only seen on Dragon Ball GT (Film), Junji Ito Collection (Saison 1) and Orange (Film)
                        # Surely a small oversight in anime-sama
                        # So it is undefined but do nothing is generaly the good reaction
                        continue

                    episodes_name += episode_name_range(int(args[0]), int(args[1]) + 1)
                case "finirListe" | "finirListeOP":
                    if not args:
                        break

                    episodes_name += episode_name_range(
                        int(args[0]),
                        int(args[0]) + number_of_episodes - len(episodes_name),
                    )
                    break
                case "newSP":
                    if not args:
                        raise NotImplementedError(
                            f"Error while parsing 'newSP'.\nPlease report this to the developer with URL: {self.url + page.lang_id}/"
                        )
                    episodes_name.append(f"Episode {args[0]}")
                case "newSPF":
                    if not args:
                        raise NotImplementedError(
                            f"Error while parsing 'newSPF'.\nPlease report this to the developer with URL: {self.url + page.lang_id}/"
                        )
                    episodes_name.append(args[0])
                case name:
                    raise NotImplementedError(
                        f"Error cannot parse '{name}'.\nPlease report this to the developer with URL: {self.url + page.lang_id}/"
                    )

        return episodes_name

    @staticmethod
    def _extend_episodes(
        current: list[tuple[str, Languages]],
        new: tuple[SeasonLangPage, list[str], list[Players]],
    ) -> list[tuple[str, Languages]]:
        """
        Extend a list of episodes AKA (name, languages) from a list names and players corresponding
        to a language while preserving the relative order of names.
        This function is intended to be used with reduce.
        """
        page, names, players_list = new  # Unpack args. This is due to reduce

        fusion = []
        curr_done = 0
        for name_new, players in zip(names, players_list):
            for pos, (name_current, languages) in enumerate(current[curr_done:]):
                if name_new == name_current:
                    languages[page.lang_id] = players
                    fusion.extend(current[curr_done : curr_done + pos + 1])
                    curr_done += pos + 1
                    break
            else:
                fusion.append((name_new, Languages({page.lang_id: players})))  # type: ignore
        fusion.extend(current[curr_done:])
        return fusion

    async def episodes(self) -> list[Episode]:
        pages = await self.get_all_pages()

        pages_with_players = [
            (page, self._get_players_from(page)) for page in pages
        ]
        pages_with_players = [
            (page, players)
            for page, players in pages_with_players
            if players and any(players)
        ]
        if not pages_with_players:
            return []

        players_list = [players for _, players in pages_with_players]
        number_of_episodes_max = max(
            len(episodes_page) for episodes_page in players_list
        )

        episodes_names = [
            self._get_episodes_names(page, len(episodes_page), number_of_episodes_max)
            for page, episodes_page in pages_with_players
        ]

        pages = [page for page, _ in pages_with_players]
        episodes: list[tuple[str, Languages]] = reduce(
            self._extend_episodes, zip(pages, episodes_names, players_list), []
        )

        return [
            Episode(
                languages,
                self.serie_name,
                self.name,
                name,
                index,
            )
            for index, (name, languages) in enumerate(episodes, start=1)
        ]

    def __repr__(self) -> str:
        return f"Season({self.name!r}, {self.serie_name!r})"

    def __str__(self) -> str:
        return self.name

    def __eq__(self, value: Any) -> bool:
        if not isinstance(value, Season):
            return False
        return self.url == value.url

    def __hash__(self) -> int:
        return hash(self.url)
