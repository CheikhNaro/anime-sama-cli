use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, List, ListItem, Paragraph, Wrap},
    Frame,
};
use ratatui_image::StatefulImage;

use crate::state::{
    AppState, BrowseMode, CatalogueItem, HistoryTab, PlanningRow, Screen,
};
use crate::theme::SOLUS_THEME;

pub fn render(frame: &mut Frame, state: &mut AppState) {
    let area = frame.area();
    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // Top Glass Navigation Bar
            Constraint::Length(1), // Divider
            Constraint::Min(8),    // Main content
            Constraint::Length(1), // Footer hints
        ])
        .split(area);

    render_top_bar(frame, root[0], state);
    render_divider(frame, root[1]);

    match state.screen {
        Screen::Home => render_home(frame, root[2], state),
        Screen::Browse(mode) => render_browse(frame, root[2], state, mode),
        Screen::Seasons(mode) => render_seasons(frame, root[2], state, mode),
        Screen::Episodes(mode) => render_episodes(frame, root[2], state, mode),
        Screen::Planning => render_planning(frame, root[2], state),
        Screen::History => render_history(frame, root[2], state),
        Screen::Settings => render_settings(frame, root[2], state),
    }

    render_footer(frame, root[3], state);

    if state.after_play.is_some() {
        render_after_play_modal(frame, area, state);
    } else if state.modal_message.is_some() {
        render_message_modal(frame, area, state);
    } else if state.loading_label.is_some() {
        render_loading_overlay(frame, area, state);
    }
}

fn render_top_bar(frame: &mut Frame, area: Rect, state: &AppState) {
    let t = SOLUS_THEME;
    let active_tab = match state.screen {
        Screen::Browse(BrowseMode::Watch)
        | Screen::Seasons(BrowseMode::Watch)
        | Screen::Episodes(BrowseMode::Watch) => 1,
        Screen::Browse(BrowseMode::Download)
        | Screen::Seasons(BrowseMode::Download)
        | Screen::Episodes(BrowseMode::Download) => 2,
        Screen::Planning => 3,
        Screen::History => 4,
        Screen::Settings => 5,
        Screen::Home => 0,
    };

    let tab_style = |idx: usize| {
        if active_tab == idx {
            Style::default()
                .fg(t.primary)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(t.text_dim)
        }
    };

    let left = Line::from(vec![
        Span::styled(" ✦ ", Style::default().fg(t.secondary).add_modifier(Modifier::BOLD)),
        Span::styled("ANIME-SAMA", Style::default().fg(t.primary).add_modifier(Modifier::BOLD)),
        Span::styled(format!(" v{}", state.version), Style::default().fg(t.text_dim)),
        Span::styled("  │  ", Style::default().fg(t.divider)),
        Span::styled("[1] Regarder  ", tab_style(1)),
        Span::styled("[2] Télécharger  ", tab_style(2)),
        Span::styled("[3] Planning  ", tab_style(3)),
        Span::styled("[4] Historique  ", tab_style(4)),
        Span::styled("[5] Config", tab_style(5)),
    ]);

    let right_text = format!("{} · {} ", state.player, state.language);
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Min(20),
            Constraint::Length(right_text.len() as u16 + 2),
        ])
        .split(area);

    frame.render_widget(Paragraph::new(left), cols[0]);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            right_text,
            Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
        )))
        .alignment(Alignment::Right),
        cols[1],
    );
}

fn render_divider(frame: &mut Frame, area: Rect) {
    let rule = "─".repeat(area.width as usize);
    frame.render_widget(
        Paragraph::new(Span::styled(rule, Style::default().fg(SOLUS_THEME.divider))),
        area,
    );
}

fn render_home(frame: &mut Frame, area: Rect, state: &AppState) {
    let t = SOLUS_THEME;
    let outer = Layout::default()
        .direction(Direction::Vertical)
        .horizontal_margin(2)
        .vertical_margin(1)
        .constraints([
            Constraint::Length(5), // Hero stage
            Constraint::Min(10),   // Bento 2x2 grid
        ])
        .split(area);

    // Hero stage
    let hero = Block::default()
        .title(Line::from(vec![
            Span::styled(" ◈ ", Style::default().fg(t.secondary)),
            Span::styled("ANIME-SAMA.TO · STREAMING & TÉLÉCHARGEMENT ", Style::default().fg(t.primary).add_modifier(Modifier::BOLD)),
        ]))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(t.border_idle));
    let hero_inner = hero.inner(outer[0]);
    frame.render_widget(hero, outer[0]);

    let hero_lines = vec![
        Line::from(vec![
            Span::styled("  Catalogue direct : ", Style::default().fg(t.text_dim)),
            Span::styled(
                format!("{} animés prêts", state.catalogues.len()),
                Style::default().fg(t.text).add_modifier(Modifier::BOLD),
            ),
            Span::styled("  ·  Lecteur : ", Style::default().fg(t.text_dim)),
            Span::styled(&state.player, Style::default().fg(t.accent).add_modifier(Modifier::BOLD)),
            Span::styled("  ·  Langue : ", Style::default().fg(t.text_dim)),
            Span::styled(&state.language, Style::default().fg(t.secondary).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(Span::styled(
            "  Sélectionnez Regarder ou Télécharger pour filtrer la liste en direct.",
            Style::default().fg(t.text_dim),
        )),
    ];
    frame.render_widget(Paragraph::new(hero_lines), hero_inner);

    // Bento 2x2 Grid
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(outer[1]);

    let top_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(rows[0]);
    let bot_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(rows[1]);

    let cards = [
        (
            "Regarder un animé",
            "[r]  Ouvre directement la liste filtrable\n     avec aperçu cover, synopsis et lecture.",
            top_cols[0],
        ),
        (
            "Télécharger un animé",
            "[t]  Ouvre directement la liste filtrable\n     pour sélectionner et télécharger des épisodes.",
            top_cols[1],
        ),
        (
            "Planning de la semaine",
            "[p]  Sorties de la semaine avec disponibilité\n     en temps réel et lecture directe.",
            bot_cols[0],
        ),
        (
            "Historique & AniList",
            "[h]  Consulter l'historique local, AniList\n     et synchroniser la progression.",
            bot_cols[1],
        ),
    ];

    for (i, (title, desc, rect)) in cards.iter().enumerate() {
        let focused = state.home_index == i;
        let border_color = if focused { t.border_focus } else { t.border_idle };
        let title_color = if focused { t.secondary } else { t.primary };
        let prefix = if focused { " ▸ " } else { "   " };

        let block = Block::default()
            .title(Line::from(Span::styled(
                format!("{prefix}{title} "),
                Style::default().fg(title_color).add_modifier(Modifier::BOLD),
            )))
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(border_color));
        let inner = block.inner(*rect);
        frame.render_widget(block, *rect);

        let body = Paragraph::new(
            desc.lines()
                .map(|l| Line::from(Span::styled(format!("  {l}"), Style::default().fg(if focused { t.text } else { t.text_dim }))))
                .collect::<Vec<_>>(),
        )
        .wrap(Wrap { trim: false });
        frame.render_widget(body, inner);
    }
}

fn render_browse(frame: &mut Frame, area: Rect, state: &mut AppState, mode: BrowseMode) {
    let t = SOLUS_THEME;
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .horizontal_margin(1)
        .constraints([
            Constraint::Length(3), // Search bar
            Constraint::Min(6),    // Split List + Preview
        ])
        .split(area);

    let mode_label = match mode {
        BrowseMode::Watch => "REGARDER",
        BrowseMode::Download => "TÉLÉCHARGER",
    };

    // Search Bar
    let search_border = if state.search_focused {
        t.border_focus
    } else {
        t.border_idle
    };
    let search_block = Block::default()
        .title(Line::from(vec![
            Span::styled(
                format!(" ◈ {mode_label} "),
                Style::default().fg(t.primary).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("[{} résultats] ", state.filtered_indices.len()),
                Style::default().fg(t.accent),
            ),
        ]))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(search_border));
    let cursor = if state.search_focused { "▌" } else { "" };
    let search_text = if state.search_query.is_empty() && !state.search_focused {
        Line::from(Span::styled(
            "  Appuyez sur / pour filtrer par nom d'animé...",
            Style::default().fg(t.text_dim),
        ))
    } else {
        Line::from(vec![
            Span::styled("  ❯ ", Style::default().fg(t.secondary).add_modifier(Modifier::BOLD)),
            Span::styled(&state.search_query, Style::default().fg(t.text)),
            Span::styled(cursor, Style::default().fg(t.primary)),
        ])
    };
    frame.render_widget(Paragraph::new(search_text).block(search_block), chunks[0]);

    // Split: List (left 48%) | Detail/Cover Preview (right 52%)
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(48), Constraint::Percentage(52)])
        .split(chunks[1]);

    let items: Vec<ListItem> = state
        .filtered_indices
        .iter()
        .map(|&idx| {
            let c = &state.catalogues[idx];
            let langs = if c.languages.is_empty() {
                String::new()
            } else {
                format!(" [{}]", c.languages.join("/"))
            };
            ListItem::new(Line::from(vec![
                Span::styled(&c.name, Style::default().fg(t.text)),
                Span::styled(langs, Style::default().fg(t.text_dim)),
            ]))
        })
        .collect();

    let list_block = Block::default()
        .title(Span::styled(" Liste des animés ", Style::default().fg(t.primary)))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(if !state.search_focused {
            t.border_focus
        } else {
            t.border_idle
        }));

    let list = List::new(items)
        .block(list_block)
        .highlight_style(
            Style::default()
                .bg(t.highlight_bg)
                .fg(t.secondary)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▸ ");
    frame.render_stateful_widget(list, cols[0], &mut state.browse_state);

    // Right Preview
    let selected = state.current_browse_catalogue().cloned();
    render_detail_preview(frame, cols[1], state, selected.as_ref());
}

fn render_detail_preview(
    frame: &mut Frame,
    area: Rect,
    state: &mut AppState,
    item: Option<&CatalogueItem>,
) {
    let t = SOLUS_THEME;
    let block = Block::default()
        .title(Span::styled(" Aperçu ", Style::default().fg(t.primary)))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(t.border_idle));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let Some(cat) = item else {
        frame.render_widget(
            Paragraph::new(Span::styled("  Aucun animé sélectionné.", Style::default().fg(t.text_dim))),
            inner,
        );
        return;
    };

    let info = state.info_cache.get(&cat.url).cloned().unwrap_or_default();
    if !info.cover_path.is_empty() {
        state.ensure_cover_protocol(&info.cover_path);
    }

    let top_h = if inner.height >= 18 { 11 } else { 7 };
    let v_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(top_h), Constraint::Min(4)])
        .split(inner);

    let top_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(18), Constraint::Min(12)])
        .split(v_chunks[0]);

    // Cover image (if available)
    if let Some(proto) = state.cover_protocols.get_mut(&info.cover_path) {
        let img_widget = StatefulImage::new(None);
        frame.render_stateful_widget(img_widget, top_cols[0], proto);
    } else {
        let placeholder = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(t.divider));
        frame.render_widget(
            Paragraph::new(" Cover")
                .style(Style::default().fg(t.text_dim))
                .block(placeholder),
            top_cols[0],
        );
    }

    // Metadata
    let type_str = if !info.r#type.is_empty() {
        info.r#type.clone()
    } else if !cat.categories.is_empty() {
        cat.categories.join(", ")
    } else {
        "—".to_string()
    };
    let langs_str = if cat.languages.is_empty() {
        "—".to_string()
    } else {
        cat.languages.join(", ")
    };
    let genres_str = if info.genre.is_empty() {
        "—".to_string()
    } else {
        info.genre.clone()
    };

    let meta = vec![
        Line::from(Span::styled(
            format!(" {}", cat.name),
            Style::default().fg(t.secondary).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled(" Type   : ", Style::default().fg(t.primary)),
            Span::styled(type_str, Style::default().fg(t.text)),
        ]),
        Line::from(vec![
            Span::styled(" Langue : ", Style::default().fg(t.primary)),
            Span::styled(langs_str, Style::default().fg(t.accent)),
        ]),
        Line::from(vec![
            Span::styled(" Genres : ", Style::default().fg(t.primary)),
            Span::styled(genres_str, Style::default().fg(t.text_dim)),
        ]),
    ];
    frame.render_widget(Paragraph::new(meta).wrap(Wrap { trim: true }), top_cols[1]);

    // Synopsis
    let syn_block = Block::default()
        .title(Span::styled(" Synopsis ", Style::default().fg(t.primary)))
        .borders(Borders::TOP)
        .border_style(Style::default().fg(t.divider));
    let syn_text = if info.synopsis.is_empty() {
        "Chargement du synopsis...".to_string()
    } else {
        info.synopsis
    };
    frame.render_widget(
        Paragraph::new(syn_text)
            .style(Style::default().fg(t.text_dim))
            .wrap(Wrap { trim: true })
            .block(syn_block),
        v_chunks[1],
    );
}

fn render_seasons(frame: &mut Frame, area: Rect, state: &mut AppState, mode: BrowseMode) {
    let t = SOLUS_THEME;
    let anime_name = state
        .selected_catalogue
        .as_ref()
        .map(|c| c.name.as_str())
        .unwrap_or("Animé");
    let tag = if mode == BrowseMode::Watch { "REGARDER" } else { "TÉLÉCHARGER" };

    let items: Vec<ListItem> = state
        .seasons
        .iter()
        .map(|s| ListItem::new(Line::from(Span::styled(&s.name, Style::default().fg(t.text)))))
        .collect();

    let block = Block::default()
        .title(Line::from(vec![
            Span::styled(format!(" ◈ {tag} · {anime_name} "), Style::default().fg(t.primary).add_modifier(Modifier::BOLD)),
            Span::styled(format!("[{} saisons] ", state.seasons.len()), Style::default().fg(t.accent)),
        ]))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(t.border_focus));

    let list = List::new(items)
        .block(block)
        .highlight_style(Style::default().bg(t.highlight_bg).fg(t.secondary).add_modifier(Modifier::BOLD))
        .highlight_symbol("▸ ");
    frame.render_stateful_widget(list, area, &mut state.season_state);
}

fn render_episodes(frame: &mut Frame, area: Rect, state: &mut AppState, mode: BrowseMode) {
    let t = SOLUS_THEME;
    let season_name = state
        .seasons
        .get(state.selected_season_idx)
        .map(|s| s.name.as_str())
        .unwrap_or("Saison");
    let anime_name = state
        .selected_catalogue
        .as_ref()
        .map(|c| c.name.as_str())
        .unwrap_or("Animé");

    let items: Vec<ListItem> = state
        .episodes
        .iter()
        .enumerate()
        .map(|(i, ep)| {
            let check = if mode == BrowseMode::Download {
                if state.download_checked.contains(&i) {
                    "✓ "
                } else {
                    "○ "
                }
            } else {
                ""
            };
            let langs = if ep.languages.is_empty() {
                String::new()
            } else {
                format!(" [{}]", ep.languages.join("/"))
            };
            ListItem::new(Line::from(vec![
                Span::styled(
                    check,
                    Style::default().fg(if state.download_checked.contains(&i) {
                        t.success
                    } else {
                        t.text_dim
                    }),
                ),
                Span::styled(&ep.name, Style::default().fg(t.text)),
                Span::styled(langs, Style::default().fg(t.text_dim)),
            ]))
        })
        .collect();

    let title = if mode == BrowseMode::Download {
        format!(
            " ◈ TÉLÉCHARGER · {anime_name} · {season_name} [{}/{} sélectionnés] ",
            state.download_checked.len(),
            state.episodes.len()
        )
    } else {
        format!(" ◈ REGARDER · {anime_name} · {season_name} [{} épisodes] ", state.episodes.len())
    };

    let block = Block::default()
        .title(Span::styled(title, Style::default().fg(t.primary).add_modifier(Modifier::BOLD)))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(t.border_focus));

    let list = List::new(items)
        .block(block)
        .highlight_style(Style::default().bg(t.highlight_bg).fg(t.secondary).add_modifier(Modifier::BOLD))
        .highlight_symbol("▸ ");
    frame.render_stateful_widget(list, area, &mut state.episode_state);
}

fn render_planning(frame: &mut Frame, area: Rect, state: &mut AppState) {
    let t = SOLUS_THEME;
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .horizontal_margin(1)
        .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
        .split(area);

    let items: Vec<ListItem> = state
        .planning_rows
        .iter()
        .map(|row| match row {
            PlanningRow::DayHeader { label } => ListItem::new(Line::from(Span::styled(
                format!("── {label} ──"),
                Style::default().fg(t.primary).add_modifier(Modifier::BOLD),
            ))),
            PlanningRow::Entry { day_idx, entry_idx } => {
                let entry = &state.planning_days[*day_idx].entries[*entry_idx];
                let dot_color = if entry.available { t.success } else { t.error };
                let time_part = if entry.time.is_empty() {
                    String::new()
                } else {
                    format!("{} · ", entry.time)
                };
                ListItem::new(Line::from(vec![
                    Span::styled("  ● ", Style::default().fg(dot_color)),
                    Span::styled(time_part, Style::default().fg(t.accent)),
                    Span::styled(&entry.title, Style::default().fg(t.text)),
                    Span::styled(
                        format!(" ({} · {})", entry.season_label, entry.lang),
                        Style::default().fg(t.text_dim),
                    ),
                ]))
            }
        })
        .collect();

    let block = Block::default()
        .title(Span::styled(" ◈ PLANNING DE LA SEMAINE ", Style::default().fg(t.primary).add_modifier(Modifier::BOLD)))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(t.border_focus));

    let list = List::new(items)
        .block(block)
        .highlight_style(Style::default().bg(t.highlight_bg).fg(t.secondary).add_modifier(Modifier::BOLD))
        .highlight_symbol("▸ ");
    frame.render_stateful_widget(list, cols[0], &mut state.planning_state);

    let preview_cat = state.current_planning_entry().map(|e| CatalogueItem {
        url: e.page_url.clone(),
        name: e.title.clone(),
        categories: vec!["Anime".to_string()],
        languages: vec![e.lang.clone()],
        image_url: e.image_url.clone(),
    });
    render_detail_preview(frame, cols[1], state, preview_cat.as_ref());
}

fn render_history(frame: &mut Frame, area: Rect, state: &mut AppState) {
    let t = SOLUS_THEME;
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .horizontal_margin(1)
        .constraints([Constraint::Length(3), Constraint::Min(6)])
        .split(area);

    let local_style = if state.history_tab == HistoryTab::Local {
        Style::default().fg(t.secondary).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(t.text_dim)
    };
    let al_style = if state.history_tab == HistoryTab::AniList {
        Style::default().fg(t.secondary).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(t.text_dim)
    };

    let bar_block = Block::default()
        .title(Line::from(vec![
            Span::styled(" ◈ HISTORIQUE ", Style::default().fg(t.primary).add_modifier(Modifier::BOLD)),
            Span::styled("[Tab: Local / AniList · s: Sync AniList] ", Style::default().fg(t.text_dim)),
        ]))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(if state.history_search_focused {
            t.border_focus
        } else {
            t.border_idle
        }));

    let filter_disp = if state.history_query.is_empty() && !state.history_search_focused {
        Span::styled("  / filtrer...", Style::default().fg(t.text_dim))
    } else {
        Span::styled(format!("  ❯ {}", state.history_query), Style::default().fg(t.text))
    };

    let bar_line = Line::from(vec![
        Span::styled("  Local ", local_style),
        Span::styled("│", Style::default().fg(t.divider)),
        Span::styled(" AniList  ", al_style),
        filter_disp,
    ]);
    frame.render_widget(Paragraph::new(bar_line).block(bar_block), chunks[0]);

    let items: Vec<ListItem> = state
        .filtered_history()
        .into_iter()
        .map(|e| {
            ListItem::new(Line::from(vec![
                Span::styled(e.anime.clone(), Style::default().fg(t.text)),
                Span::styled(format!(" — S{}, Ep{}", e.season, e.episode), Style::default().fg(t.accent)),
            ]))
        })
        .collect();

    let list_block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(t.border_focus));
    let list = List::new(items)
        .block(list_block)
        .highlight_style(Style::default().bg(t.highlight_bg).fg(t.secondary).add_modifier(Modifier::BOLD))
        .highlight_symbol("▸ ");
    frame.render_stateful_widget(list, chunks[1], &mut state.history_state);
}

fn render_settings(frame: &mut Frame, area: Rect, state: &AppState) {
    let t = SOLUS_THEME;
    let block = Block::default()
        .title(Span::styled(" ◈ CONFIGURATION ", Style::default().fg(t.primary).add_modifier(Modifier::BOLD)))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(t.border_focus));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let rows = [
        ("Lecteur vidéo par défaut", state.player.as_str()),
        ("Langue par défaut", state.language.as_str()),
    ];

    let mut lines = vec![Line::from("")];
    for (i, (label, val)) in rows.iter().enumerate() {
        let focused = state.settings_index == i;
        let ptr = if focused { "  ▸ " } else { "    " };
        lines.push(Line::from(vec![
            Span::styled(ptr, Style::default().fg(t.secondary)),
            Span::styled(
                format!("{label:<28} : "),
                Style::default().fg(if focused { t.text } else { t.text_dim }),
            ),
            Span::styled(
                format!("[ {val} ]"),
                Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
            ),
        ]));
        lines.push(Line::from(""));
    }
    lines.push(Line::from(Span::styled(
        "  Appuyez sur Entrée ou ←/→ pour basculer une option.",
        Style::default().fg(t.text_dim),
    )));
    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_after_play_modal(frame: &mut Frame, area: Rect, state: &AppState) {
    let Some(ap) = state.after_play.as_ref() else {
        return;
    };
    let t = SOLUS_THEME;
    let modal_area = centered_rect(52, 45, area);
    frame.render_widget(Clear, modal_area);

    let block = Block::default()
        .title(Span::styled(
            format!(" ✦ {} · Épisode {} ", ap.anime_name, ap.episode_num),
            Style::default().fg(t.primary).add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(t.border_focus));
    let inner = block.inner(modal_area);
    frame.render_widget(block, modal_area);

    let mut options: Vec<(&str, &str)> = Vec::new();
    if ap.has_next {
        options.push(("Épisode suivant", "n"));
    }
    options.push(("Rejouer l'épisode", "r"));
    if ap.has_prev {
        options.push(("Épisode précédent", "p"));
    }
    if ap.has_next_season && !ap.has_next {
        options.push(("Saison suivante", "s"));
    }
    options.push(("Menu principal", "m"));
    options.push(("Quitter", "q"));

    let mut lines = vec![Line::from("")];
    for (i, (label, key)) in options.iter().enumerate() {
        let focused = ap.selected == i;
        let ptr = if focused { "  ▸ " } else { "    " };
        lines.push(Line::from(vec![
            Span::styled(ptr, Style::default().fg(t.secondary)),
            Span::styled(format!("[{key}] "), Style::default().fg(t.text_dim)),
            Span::styled(
                *label,
                Style::default()
                    .fg(if focused { t.text } else { t.text_dim })
                    .add_modifier(if focused { Modifier::BOLD } else { Modifier::empty() }),
            ),
        ]));
    }
    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_message_modal(frame: &mut Frame, area: Rect, state: &AppState) {
    let Some((title, body, is_error)) = state.modal_message.as_ref() else {
        return;
    };
    let t = SOLUS_THEME;
    let modal_area = centered_rect(56, 32, area);
    frame.render_widget(Clear, modal_area);

    let border_col = if *is_error { t.error } else { t.primary };
    let block = Block::default()
        .title(Span::styled(
            format!(" {title} "),
            Style::default().fg(border_col).add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_col));
    let inner = block.inner(modal_area);
    frame.render_widget(block, modal_area);

    let text = vec![
        Line::from(""),
        Line::from(Span::styled(format!("  {body}"), Style::default().fg(t.text))),
        Line::from(""),
        Line::from(Span::styled("  Appuyez sur Entrée ou Échap...", Style::default().fg(t.text_dim))),
    ];
    frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: true }), inner);
}

fn render_loading_overlay(frame: &mut Frame, area: Rect, state: &AppState) {
    let Some(label) = state.loading_label.as_ref() else {
        return;
    };
    let t = SOLUS_THEME;
    let spinners = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
    let sym = spinners[state.tick % spinners.len()];
    let box_area = centered_rect(46, 18, area);
    frame.render_widget(Clear, box_area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(t.primary));
    let inner = block.inner(box_area);
    frame.render_widget(block, box_area);

    let line = Line::from(vec![
        Span::styled(format!("  {sym} "), Style::default().fg(t.secondary).add_modifier(Modifier::BOLD)),
        Span::styled(label, Style::default().fg(t.text)),
    ]);
    frame.render_widget(Paragraph::new(vec![Line::from(""), line]), inner);
}

fn render_footer(frame: &mut Frame, area: Rect, state: &AppState) {
    let t = SOLUS_THEME;
    let hints = match state.screen {
        Screen::Home => " ↑↓/←→ naviguer · Entrée valider · [1-5] onglets · q quitter",
        Screen::Browse(_) => " Taper pour filtrer · ↑↓ naviguer · Tab basculer focus · Entrée valider · Échap retour",
        Screen::Seasons(_) => " ↑↓/jk naviguer · Entrée valider · Échap retour",
        Screen::Episodes(BrowseMode::Download) => {
            " ↑↓/jk naviguer · Espace sélectionner · a tout cocher · Entrée télécharger · Échap retour"
        }
        Screen::Episodes(BrowseMode::Watch) => " ↑↓/jk naviguer · Entrée regarder · Échap retour",
        Screen::Planning => " ↑↓/jk naviguer · Entrée regarder · Échap retour",
        Screen::History => " Tab Local/AniList · / filtrer · s sync AniList · Échap retour",
        Screen::Settings => " ↑↓ naviguer · Entrée / ←→ modifier · Échap retour",
    };
    frame.render_widget(
        Paragraph::new(Span::styled(hints, Style::default().fg(t.text_dim))),
        area,
    );
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}
