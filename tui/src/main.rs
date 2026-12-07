mod bridge;
mod state;
mod theme;
mod ui;

use std::env;
use std::io;
use std::process::Command;
use std::time::{Duration, Instant};

use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use ratatui_image::picker::Picker;
use serde_json::json;

use bridge::Bridge;
use state::{
    AfterPlayState, AnimeInfo, AppState, BrowseMode, CatalogueItem, EpisodeItem, HistoryEntry,
    HistoryTab, PendingAction, PlanningDayItem, PlanningRow, Screen, SeasonItem,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let python_exe = env::var("ANIME_SAMA_PYTHON").unwrap_or_else(|_| "python3".to_string());
    let mut bridge = Bridge::spawn(&python_exe).map_err(|e| io::Error::other(e))?;

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;

    let picker = Picker::from_termios().ok().or_else(|| Some(Picker::new((8, 16))));
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    let mut state = AppState::new(picker);

    let init_id = bridge.send("init", json!({}));
    state.pending.insert(init_id, PendingAction::Init);

    let cat_id = bridge.send("catalogues", json!({}));
    state.pending.insert(cat_id, PendingAction::LoadCatalogues);
    state.loading_label = Some("Chargement du catalogue...".to_string());

    let res = run_loop(&mut terminal, &mut bridge, &mut state);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    if let Err(err) = res {
        eprintln!("Erreur TUI: {err}");
    }
    Ok(())
}

fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    bridge: &mut Bridge,
    state: &mut AppState,
) -> io::Result<()> {
    while !state.should_quit {
        state.tick = state.tick.wrapping_add(1);
        drain_bridge(terminal, bridge, state)?;
        flush_debounced_preview(bridge, state);

        terminal.draw(|frame| ui::render(frame, state))?;

        if event::poll(Duration::from_millis(75))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    if key.code == KeyCode::Char('c')
                        && key.modifiers.contains(KeyModifiers::CONTROL)
                    {
                        state.should_quit = true;
                        break;
                    }
                    handle_key(key.code, bridge, state);
                }
            }
        }
    }
    Ok(())
}

fn drain_bridge(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    bridge: &mut Bridge,
    state: &mut AppState,
) -> io::Result<()> {
    while let Ok(resp) = bridge.rx.try_recv() {
        let Some(action) = state.pending.remove(&resp.id) else {
            continue;
        };

        if !resp.ok {
            if action != PendingAction::LoadAnimeInfo {
                state.loading_label = None;
                state.modal_message = Some((
                    "Erreur".to_string(),
                    resp.error.unwrap_or_else(|| "Erreur inconnue.".to_string()),
                    true,
                ));
            }
            continue;
        }

        let Some(data) = resp.data else {
            continue;
        };

        match action {
            PendingAction::Init => {
                if let Some(v) = data.get("version").and_then(|x| x.as_str()) {
                    state.version = v.to_string();
                }
                if let Some(p) = data.get("player").and_then(|x| x.as_str()) {
                    state.player = p.to_string();
                }
                if let Some(l) = data.get("language").and_then(|x| x.as_str()) {
                    state.language = l.to_string();
                }
            }
            PendingAction::LoadCatalogues => {
                state.loading_label = None;
                if let Some(arr) = data.get("items") {
                    if let Ok(items) = serde_json::from_value::<Vec<CatalogueItem>>(arr.clone()) {
                        state.catalogues = items;
                        state.apply_catalogue_filter();
                        request_current_preview(bridge, state);
                    }
                }
            }
            PendingAction::LoadAnimeInfo => {
                let req_url = state.pending_info_urls.remove(&resp.id);
                if let Ok(info) = serde_json::from_value::<AnimeInfo>(data.clone()) {
                    let url = data
                        .get("url")
                        .and_then(|x| x.as_str())
                        .map(String::from)
                        .or(req_url)
                        .unwrap_or_default();
                    if !url.is_empty() {
                        state.info_cache.insert(url, info);
                    }
                }
            }
            PendingAction::LoadSeasons => {
                state.loading_label = None;
                if let Some(arr) = data.get("items") {
                    if let Ok(items) = serde_json::from_value::<Vec<SeasonItem>>(arr.clone()) {
                        if items.is_empty() {
                            state.modal_message = Some((
                                "Indisponible".to_string(),
                                "Aucune saison vidéo disponible (peut-être un scan).".to_string(),
                                false,
                            ));
                        } else {
                            state.seasons = items;
                            state.season_state.select(Some(0));
                            if let Screen::Browse(mode) = state.screen {
                                state.screen = Screen::Seasons(mode);
                            }
                        }
                    }
                }
            }
            PendingAction::LoadEpisodes => {
                state.loading_label = None;
                if let Some(arr) = data.get("items") {
                    if let Ok(items) = serde_json::from_value::<Vec<EpisodeItem>>(arr.clone()) {
                        if items.is_empty() {
                            state.modal_message = Some((
                                "Indisponible".to_string(),
                                "Aucun épisode disponible pour cette saison.".to_string(),
                                false,
                            ));
                        } else {
                            state.episodes = items;
                            state.episode_state.select(Some(0));
                            state.download_checked.clear();
                            if let Screen::Seasons(mode) = state.screen {
                                state.screen = Screen::Episodes(mode);
                            }
                        }
                    }
                }
            }
            PendingAction::PlayEpisode => {
                state.loading_label = None;
                if let Some(cmd_arr) = data.get("cmd").and_then(|x| x.as_array()) {
                    let cmd: Vec<String> = cmd_arr
                        .iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect();
                    if !cmd.is_empty() {
                        run_external_player(terminal, &cmd)?;
                        let anime_name = state
                            .selected_catalogue
                            .as_ref()
                            .map(|c| c.name.clone())
                            .unwrap_or_else(|| "Animé".to_string());
                        state.after_play = Some(AfterPlayState {
                            anime_name,
                            episode_num: state.selected_episode_idx + 1,
                            has_next: state.selected_episode_idx + 1 < state.episodes.len(),
                            has_prev: state.selected_episode_idx > 0,
                            has_next_season: state.selected_season_idx + 1 < state.seasons.len(),
                            selected: 0,
                            from_planning: false,
                        });
                    }
                }
            }
            PendingAction::PlanningPlay => {
                state.loading_label = None;
                if let Some(arr) = data.get("episodes") {
                    if let Ok(eps) = serde_json::from_value::<Vec<EpisodeItem>>(arr.clone()) {
                        state.episodes = eps;
                    }
                }
                let ep_idx = data
                    .get("ep_index")
                    .and_then(|x| x.as_u64())
                    .unwrap_or(0) as usize;
                let season_url = data
                    .get("season_url")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string();
                let season_name = data
                    .get("season_name")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string();
                let serie_name = data
                    .get("serie_name")
                    .and_then(|x| x.as_str())
                    .unwrap_or("Animé")
                    .to_string();

                state.seasons = vec![SeasonItem {
                    url: season_url,
                    name: season_name,
                    serie_name: serie_name.clone(),
                }];
                state.selected_season_idx = 0;
                state.selected_episode_idx = ep_idx;
                state.selected_catalogue = Some(CatalogueItem {
                    url: String::new(),
                    name: serie_name.clone(),
                    categories: vec![],
                    languages: vec![],
                    image_url: String::new(),
                });

                if let Some(cmd_arr) = data.get("cmd").and_then(|x| x.as_array()) {
                    let cmd: Vec<String> = cmd_arr
                        .iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect();
                    if !cmd.is_empty() {
                        run_external_player(terminal, &cmd)?;
                        state.after_play = Some(AfterPlayState {
                            anime_name: serie_name,
                            episode_num: ep_idx + 1,
                            has_next: ep_idx + 1 < state.episodes.len(),
                            has_prev: ep_idx > 0,
                            has_next_season: false,
                            selected: 0,
                            from_planning: true,
                        });
                    }
                }
            }
            PendingAction::DownloadEpisodes => {
                state.loading_label = None;
                let count = data.get("count").and_then(|x| x.as_u64()).unwrap_or(0);
                let path = data.get("path").and_then(|x| x.as_str()).unwrap_or("");
                state.download_checked.clear();
                state.modal_message = Some((
                    "Téléchargement terminé".to_string(),
                    format!("{count} épisode(s) téléchargé(s) dans :\n{path}"),
                    false,
                ));
            }
            PendingAction::LoadPlanning => {
                state.loading_label = None;
                if let Some(arr) = data.get("days") {
                    if let Ok(days) = serde_json::from_value::<Vec<PlanningDayItem>>(arr.clone()) {
                        let mut rows = Vec::new();
                        for (di, day) in days.iter().enumerate() {
                            let label = if day.date.is_empty() {
                                day.day_name.clone()
                            } else {
                                format!("{} ({})", day.day_name, day.date)
                            };
                            rows.push(PlanningRow::DayHeader { label });
                            for (ei, _) in day.entries.iter().enumerate() {
                                rows.push(PlanningRow::Entry {
                                    day_idx: di,
                                    entry_idx: ei,
                                });
                            }
                        }
                        state.planning_days = days;
                        state.planning_rows = rows;
                        let first_entry = state
                            .planning_rows
                            .iter()
                            .position(|r| matches!(r, PlanningRow::Entry { .. }))
                            .unwrap_or(0);
                        if !state.planning_rows.is_empty() {
                            state.planning_state.select(Some(first_entry));
                        }
                        request_current_preview(bridge, state);
                    }
                }
            }
            PendingAction::LoadHistory => {
                state.loading_label = None;
                if let Some(loc) = data.get("local") {
                    if let Ok(items) = serde_json::from_value::<Vec<HistoryEntry>>(loc.clone()) {
                        state.history_local = items;
                    }
                }
                if let Some(al) = data.get("anilist") {
                    if let Ok(items) = serde_json::from_value::<Vec<HistoryEntry>>(al.clone()) {
                        state.history_anilist = items;
                    }
                }
                if !state.filtered_history().is_empty() {
                    state.history_state.select(Some(0));
                }
            }
            PendingAction::PushAniList => {
                state.loading_label = None;
                let ok = data.get("ok").and_then(|x| x.as_bool()).unwrap_or(false);
                let msg = data
                    .get("message")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string();
                state.modal_message = Some((
                    if ok { "AniList synchronisé" } else { "AniList" }.to_string(),
                    msg,
                    !ok,
                ));
            }
            PendingAction::SaveConfig => {
                state.loading_label = None;
            }
        }
    }
    Ok(())
}

fn run_external_player(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    cmd: &[String],
) -> io::Result<()> {
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    let _ = Command::new(&cmd[0]).args(&cmd[1..]).status();

    enable_raw_mode()?;
    execute!(terminal.backend_mut(), EnterAlternateScreen)?;
    terminal.clear()?;
    Ok(())
}

fn request_current_preview(_bridge: &mut Bridge, state: &mut AppState) {
    let target = match state.screen {
        Screen::Browse(_) => state
            .current_browse_catalogue()
            .map(|c| (c.url.clone(), c.image_url.clone())),
        Screen::Planning => state
            .current_planning_entry()
            .map(|e| (e.page_url.clone(), e.image_url.clone())),
        _ => None,
    };

    let Some((url, image_url)) = target else {
        state.pending_preview = None;
        return;
    };
    if url.is_empty() || state.info_cache.contains_key(&url) {
        state.pending_preview = None;
        return;
    }
    state.pending_preview = Some((url, image_url, Instant::now()));
}

fn flush_debounced_preview(bridge: &mut Bridge, state: &mut AppState) {
    let Some((url, image_url, scheduled_at)) = state.pending_preview.as_ref() else {
        return;
    };
    if scheduled_at.elapsed() < Duration::from_millis(160) {
        return;
    }
    let url = url.clone();
    let image_url = image_url.clone();
    state.pending_preview = None;

    if state.info_cache.contains_key(&url)
        || state.pending_info_urls.values().any(|u| u == &url)
    {
        return;
    }
    let id = bridge.send("anime_info", json!({ "url": url, "image_url": image_url }));
    state.pending.insert(id, PendingAction::LoadAnimeInfo);
    state.pending_info_urls.insert(id, url);
}

fn handle_key(code: KeyCode, bridge: &mut Bridge, state: &mut AppState) {
    // Modal message takes priority
    if state.modal_message.is_some() {
        if matches!(code, KeyCode::Enter | KeyCode::Esc | KeyCode::Char(' ')) {
            state.modal_message = None;
        }
        return;
    }

    // After-play modal
    if state.after_play.is_some() {
        handle_after_play_key(code, bridge, state);
        return;
    }

    // Ignore input while blocking action loads
    if state.loading_label.is_some() {
        if code == KeyCode::Esc {
            state.loading_label = None;
        }
        return;
    }

    // Global tab shortcuts when not typing in search
    let typing = (matches!(state.screen, Screen::Browse(_)) && state.search_focused)
        || (state.screen == Screen::History && state.history_search_focused);

    if !typing {
        match code {
            KeyCode::Char('q') => {
                state.should_quit = true;
                return;
            }
            KeyCode::Char('1') => {
                open_browse(BrowseMode::Watch, bridge, state);
                return;
            }
            KeyCode::Char('2') => {
                open_browse(BrowseMode::Download, bridge, state);
                return;
            }
            KeyCode::Char('3') => {
                open_planning(bridge, state);
                return;
            }
            KeyCode::Char('4') => {
                open_history(bridge, state);
                return;
            }
            KeyCode::Char('5') => {
                state.screen = Screen::Settings;
                return;
            }
            _ => {}
        }
    }

    match state.screen {
        Screen::Home => handle_home_key(code, bridge, state),
        Screen::Browse(mode) => handle_browse_key(code, mode, bridge, state),
        Screen::Seasons(mode) => handle_seasons_key(code, mode, bridge, state),
        Screen::Episodes(mode) => handle_episodes_key(code, mode, bridge, state),
        Screen::Planning => handle_planning_key(code, bridge, state),
        Screen::History => handle_history_key(code, bridge, state),
        Screen::Settings => handle_settings_key(code, bridge, state),
    }
}

fn open_browse(mode: BrowseMode, bridge: &mut Bridge, state: &mut AppState) {
    state.screen = Screen::Browse(mode);
    state.search_focused = true;
    state.search_query.clear();
    state.apply_catalogue_filter();
    if state.catalogues.is_empty() {
        state.loading_label = Some("Chargement du catalogue...".to_string());
        let id = bridge.send("catalogues", json!({}));
        state.pending.insert(id, PendingAction::LoadCatalogues);
    } else {
        request_current_preview(bridge, state);
    }
}

fn open_planning(bridge: &mut Bridge, state: &mut AppState) {
    state.screen = Screen::Planning;
    if state.planning_days.is_empty() {
        state.loading_label = Some("Chargement du planning...".to_string());
        let id = bridge.send("planning", json!({}));
        state.pending.insert(id, PendingAction::LoadPlanning);
    } else {
        request_current_preview(bridge, state);
    }
}

fn open_history(bridge: &mut Bridge, state: &mut AppState) {
    state.screen = Screen::History;
    state.history_search_focused = false;
    state.loading_label = Some("Chargement de l'historique...".to_string());
    let id = bridge.send("history", json!({}));
    state.pending.insert(id, PendingAction::LoadHistory);
}

fn handle_home_key(code: KeyCode, bridge: &mut Bridge, state: &mut AppState) {
    match code {
        KeyCode::Left | KeyCode::Char('h') => {
            if state.home_index % 2 == 1 {
                state.home_index -= 1;
            }
        }
        KeyCode::Right | KeyCode::Char('l') => {
            if state.home_index % 2 == 0 {
                state.home_index += 1;
            }
        }
        KeyCode::Up | KeyCode::Char('k') => {
            if state.home_index >= 2 {
                state.home_index -= 2;
            }
        }
        KeyCode::Down | KeyCode::Char('j') => {
            if state.home_index < 2 {
                state.home_index += 2;
            }
        }
        KeyCode::Char('r') => open_browse(BrowseMode::Watch, bridge, state),
        KeyCode::Char('t') => open_browse(BrowseMode::Download, bridge, state),
        KeyCode::Char('p') => open_planning(bridge, state),
        KeyCode::Enter => match state.home_index {
            0 => open_browse(BrowseMode::Watch, bridge, state),
            1 => open_browse(BrowseMode::Download, bridge, state),
            2 => open_planning(bridge, state),
            3 => open_history(bridge, state),
            _ => {}
        },
        _ => {}
    }
}

fn handle_browse_key(code: KeyCode, _mode: BrowseMode, bridge: &mut Bridge, state: &mut AppState) {
    match code {
        KeyCode::Esc => {
            if state.search_focused && !state.search_query.is_empty() {
                state.search_query.clear();
                state.apply_catalogue_filter();
                request_current_preview(bridge, state);
            } else {
                state.screen = Screen::Home;
            }
        }
        KeyCode::Tab => {
            state.search_focused = !state.search_focused;
        }
        KeyCode::Char('/') if !state.search_focused => {
            state.search_focused = true;
        }
        KeyCode::Up => {
            move_list(&mut state.browse_state, state.filtered_indices.len(), -1);
            request_current_preview(bridge, state);
        }
        KeyCode::Down => {
            move_list(&mut state.browse_state, state.filtered_indices.len(), 1);
            request_current_preview(bridge, state);
        }
        KeyCode::PageUp => {
            move_list(&mut state.browse_state, state.filtered_indices.len(), -10);
            request_current_preview(bridge, state);
        }
        KeyCode::PageDown => {
            move_list(&mut state.browse_state, state.filtered_indices.len(), 10);
            request_current_preview(bridge, state);
        }
        KeyCode::Enter => {
            if let Some(cat) = state.current_browse_catalogue().cloned() {
                state.selected_catalogue = Some(cat.clone());
                state.loading_label = Some(format!("Chargement des saisons de {}...", cat.name));
                let id = bridge.send("seasons", json!({ "url": cat.url, "name": cat.name }));
                state.pending.insert(id, PendingAction::LoadSeasons);
            }
        }
        KeyCode::Backspace if state.search_focused => {
            state.search_query.pop();
            state.apply_catalogue_filter();
            request_current_preview(bridge, state);
        }
        KeyCode::Char(c) if state.search_focused => {
            state.search_query.push(c);
            state.apply_catalogue_filter();
            request_current_preview(bridge, state);
        }
        KeyCode::Char('k') if !state.search_focused => {
            move_list(&mut state.browse_state, state.filtered_indices.len(), -1);
            request_current_preview(bridge, state);
        }
        KeyCode::Char('j') if !state.search_focused => {
            move_list(&mut state.browse_state, state.filtered_indices.len(), 1);
            request_current_preview(bridge, state);
        }
        _ => {}
    }
}

fn handle_seasons_key(code: KeyCode, mode: BrowseMode, bridge: &mut Bridge, state: &mut AppState) {
    match code {
        KeyCode::Esc | KeyCode::Backspace => {
            state.screen = Screen::Browse(mode);
        }
        KeyCode::Up | KeyCode::Char('k') => {
            move_list(&mut state.season_state, state.seasons.len(), -1);
        }
        KeyCode::Down | KeyCode::Char('j') => {
            move_list(&mut state.season_state, state.seasons.len(), 1);
        }
        KeyCode::Enter => {
            if let Some(idx) = state.season_state.selected() {
                if let Some(s) = state.seasons.get(idx).cloned() {
                    state.selected_season_idx = idx;
                    state.loading_label = Some(format!("Chargement des épisodes ({})...", s.name));
                    let id = bridge.send(
                        "episodes",
                        json!({ "url": s.url, "name": s.name, "serie_name": s.serie_name }),
                    );
                    state.pending.insert(id, PendingAction::LoadEpisodes);
                }
            }
        }
        _ => {}
    }
}

fn handle_episodes_key(code: KeyCode, mode: BrowseMode, bridge: &mut Bridge, state: &mut AppState) {
    match code {
        KeyCode::Esc | KeyCode::Backspace => {
            state.screen = Screen::Seasons(mode);
        }
        KeyCode::Up | KeyCode::Char('k') => {
            move_list(&mut state.episode_state, state.episodes.len(), -1);
        }
        KeyCode::Down | KeyCode::Char('j') => {
            move_list(&mut state.episode_state, state.episodes.len(), 1);
        }
        KeyCode::Char(' ') if mode == BrowseMode::Download => {
            if let Some(idx) = state.episode_state.selected() {
                if !state.download_checked.remove(&idx) {
                    state.download_checked.insert(idx);
                }
            }
        }
        KeyCode::Char('a') if mode == BrowseMode::Download => {
            if state.download_checked.len() == state.episodes.len() {
                state.download_checked.clear();
            } else {
                state.download_checked = (0..state.episodes.len()).collect();
            }
        }
        KeyCode::Enter => {
            if mode == BrowseMode::Watch {
                if let Some(ep_idx) = state.episode_state.selected() {
                    trigger_play(ep_idx, bridge, state);
                }
            } else {
                let mut indices: Vec<usize> = state.download_checked.iter().copied().collect();
                if indices.is_empty() {
                    if let Some(idx) = state.episode_state.selected() {
                        indices.push(idx);
                    }
                }
                indices.sort_unstable();
                if !indices.is_empty() {
                    if let (Some(cat), Some(season)) = (
                        state.selected_catalogue.as_ref(),
                        state.seasons.get(state.selected_season_idx),
                    ) {
                        state.loading_label = Some(format!(
                            "Téléchargement de {} épisode(s)...",
                            indices.len()
                        ));
                        let id = bridge.send(
                            "download",
                            json!({
                                "serie_url": cat.url,
                                "serie_name": cat.name,
                                "season_url": season.url,
                                "season_name": season.name,
                                "ep_indices": indices,
                                "lang": state.language,
                            }),
                        );
                        state.pending.insert(id, PendingAction::DownloadEpisodes);
                    }
                }
            }
        }
        _ => {}
    }
}

fn trigger_play(ep_idx: usize, bridge: &mut Bridge, state: &mut AppState) {
    let Some(season) = state.seasons.get(state.selected_season_idx) else {
        return;
    };
    state.selected_episode_idx = ep_idx;
    state.loading_label = Some(format!("Résolution du flux (Épisode {})...", ep_idx + 1));
    let id = bridge.send(
        "play",
        json!({
            "season_url": season.url,
            "season_name": season.name,
            "serie_name": season.serie_name,
            "season_index": state.selected_season_idx,
            "ep_index": ep_idx,
            "player": state.player,
            "lang": state.language,
        }),
    );
    state.pending.insert(id, PendingAction::PlayEpisode);
}

fn handle_planning_key(code: KeyCode, bridge: &mut Bridge, state: &mut AppState) {
    match code {
        KeyCode::Esc | KeyCode::Backspace => {
            state.screen = Screen::Home;
        }
        KeyCode::Up | KeyCode::Char('k') => {
            move_list(&mut state.planning_state, state.planning_rows.len(), -1);
            request_current_preview(bridge, state);
        }
        KeyCode::Down | KeyCode::Char('j') => {
            move_list(&mut state.planning_state, state.planning_rows.len(), 1);
            request_current_preview(bridge, state);
        }
        KeyCode::Enter => {
            if let Some(entry) = state.current_planning_entry().cloned() {
                if !entry.available {
                    state.modal_message = Some((
                        "Non disponible".to_string(),
                        "Épisode pas encore sorti. Veuillez patienter !".to_string(),
                        false,
                    ));
                    return;
                }
                state.loading_label = Some(format!("Chargement de {}...", entry.title));
                let id = bridge.send(
                    "planning_play",
                    json!({
                        "url": entry.url,
                        "title": entry.title,
                        "lang": entry.lang,
                        "player": state.player,
                    }),
                );
                state.pending.insert(id, PendingAction::PlanningPlay);
            }
        }
        _ => {}
    }
}

fn handle_history_key(code: KeyCode, bridge: &mut Bridge, state: &mut AppState) {
    if state.history_search_focused {
        match code {
            KeyCode::Esc | KeyCode::Enter => state.history_search_focused = false,
            KeyCode::Backspace => {
                state.history_query.pop();
                state.history_state.select(Some(0));
            }
            KeyCode::Char(c) => {
                state.history_query.push(c);
                state.history_state.select(Some(0));
            }
            _ => {}
        }
        return;
    }

    match code {
        KeyCode::Esc | KeyCode::Backspace => state.screen = Screen::Home,
        KeyCode::Tab => {
            state.history_tab = match state.history_tab {
                HistoryTab::Local => HistoryTab::AniList,
                HistoryTab::AniList => HistoryTab::Local,
            };
            state.history_state.select(Some(0));
        }
        KeyCode::Char('/') => state.history_search_focused = true,
        KeyCode::Char('s') => {
            state.loading_label = Some("Synchronisation AniList...".to_string());
            let id = bridge.send("anilist_push", json!({}));
            state.pending.insert(id, PendingAction::PushAniList);
        }
        KeyCode::Up | KeyCode::Char('k') => {
            let len = state.filtered_history().len();
            move_list(&mut state.history_state, len, -1);
        }
        KeyCode::Down | KeyCode::Char('j') => {
            let len = state.filtered_history().len();
            move_list(&mut state.history_state, len, 1);
        }
        _ => {}
    }
}

fn handle_settings_key(code: KeyCode, bridge: &mut Bridge, state: &mut AppState) {
    match code {
        KeyCode::Esc | KeyCode::Backspace => state.screen = Screen::Home,
        KeyCode::Up | KeyCode::Char('k') => {
            state.settings_index = (state.settings_index + 1) % 2;
        }
        KeyCode::Down | KeyCode::Char('j') => {
            state.settings_index = (state.settings_index + 1) % 2;
        }
        KeyCode::Enter | KeyCode::Left | KeyCode::Right | KeyCode::Char(' ') => {
            if state.settings_index == 0 {
                state.player = if state.player == "MPV" {
                    "VLC".to_string()
                } else {
                    "MPV".to_string()
                };
            } else {
                state.language = if state.language == "VOSTFR" {
                    "VF".to_string()
                } else {
                    "VOSTFR".to_string()
                };
            }
            let id = bridge.send(
                "set_config",
                json!({ "player": state.player, "language": state.language }),
            );
            state.pending.insert(id, PendingAction::SaveConfig);
        }
        _ => {}
    }
}

fn handle_after_play_key(code: KeyCode, bridge: &mut Bridge, state: &mut AppState) {
    let Some(mut ap) = state.after_play.take() else {
        return;
    };

    let mut actions: Vec<&str> = Vec::new();
    if ap.has_next {
        actions.push("next");
    }
    actions.push("replay");
    if ap.has_prev {
        actions.push("prev");
    }
    if ap.has_next_season && !ap.has_next {
        actions.push("next_season");
    }
    actions.push("menu");
    actions.push("quit");

    let chosen = match code {
        KeyCode::Up | KeyCode::Char('k') => {
            ap.selected = (ap.selected + actions.len() - 1) % actions.len();
            state.after_play = Some(ap);
            return;
        }
        KeyCode::Down | KeyCode::Char('j') => {
            ap.selected = (ap.selected + 1) % actions.len();
            state.after_play = Some(ap);
            return;
        }
        KeyCode::Enter => actions[ap.selected],
        KeyCode::Char('n') if ap.has_next => "next",
        KeyCode::Char('r') => "replay",
        KeyCode::Char('p') if ap.has_prev => "prev",
        KeyCode::Char('s') if ap.has_next_season && !ap.has_next => "next_season",
        KeyCode::Char('m') | KeyCode::Esc => "menu",
        KeyCode::Char('q') => "quit",
        _ => {
            state.after_play = Some(ap);
            return;
        }
    };

    match chosen {
        "next" => trigger_play(state.selected_episode_idx + 1, bridge, state),
        "replay" => trigger_play(state.selected_episode_idx, bridge, state),
        "prev" => trigger_play(state.selected_episode_idx.saturating_sub(1), bridge, state),
        "next_season" => {
            state.selected_season_idx += 1;
            if let Some(s) = state.seasons.get(state.selected_season_idx).cloned() {
                state.loading_label = Some(format!("Chargement de {}...", s.name));
                let id = bridge.send(
                    "episodes",
                    json!({ "url": s.url, "name": s.name, "serie_name": s.serie_name }),
                );
                state.pending.insert(id, PendingAction::LoadEpisodes);
            }
        }
        "menu" => {
            state.screen = if ap.from_planning {
                Screen::Planning
            } else {
                Screen::Home
            };
        }
        "quit" => state.should_quit = true,
        _ => {}
    }
}

fn move_list(list_state: &mut ratatui::widgets::ListState, len: usize, delta: isize) {
    if len == 0 {
        list_state.select(None);
        return;
    }
    let cur = list_state.selected().unwrap_or(0) as isize;
    let next = (cur + delta).rem_euclid(len as isize) as usize;
    list_state.select(Some(next));
}
