use ratatui::widgets::ListState;
use ratatui_image::{picker::Picker, protocol::StatefulProtocol};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowseMode {
    Watch,
    Download,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Home,
    Browse(BrowseMode),
    Seasons(BrowseMode),
    Episodes(BrowseMode),
    Planning,
    History,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryTab {
    Local,
    AniList,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CatalogueItem {
    pub url: String,
    pub name: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub image_url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SeasonItem {
    pub url: String,
    pub name: String,
    pub serie_name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EpisodeItem {
    pub index: usize,
    pub name: String,
    #[serde(default)]
    pub languages: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlanningEntryItem {
    pub title: String,
    pub time: String,
    pub lang: String,
    pub url: String,
    pub season_label: String,
    pub available: bool,
    pub page_url: String,
    pub image_url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlanningDayItem {
    pub day_name: String,
    pub date: String,
    pub entries: Vec<PlanningEntryItem>,
}

#[derive(Debug, Clone)]
pub enum PlanningRow {
    DayHeader { label: String },
    Entry { day_idx: usize, entry_idx: usize },
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct AnimeInfo {
    #[serde(default)]
    pub synopsis: String,
    #[serde(default)]
    pub genre: String,
    #[serde(default)]
    pub r#type: String,
    #[serde(default)]
    pub cover_path: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HistoryEntry {
    #[serde(default)]
    pub anime: String,
    #[serde(default)]
    pub season: u32,
    #[serde(default)]
    pub episode: u32,
}

#[derive(Debug, Clone)]
pub struct AfterPlayState {
    pub anime_name: String,
    pub episode_num: usize,
    pub has_next: bool,
    pub has_prev: bool,
    pub has_next_season: bool,
    pub selected: usize,
    pub from_planning: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingAction {
    Init,
    LoadCatalogues,
    LoadAnimeInfo,
    LoadSeasons,
    LoadEpisodes,
    PlayEpisode,
    DownloadEpisodes,
    LoadPlanning,
    PlanningPlay,
    LoadHistory,
    PushAniList,
    SaveConfig,
}

pub struct AppState {
    pub version: String,
    pub player: String,
    pub language: String,

    pub screen: Screen,
    pub home_index: usize,

    // Browse / Search (Regarder / Télécharger)
    pub catalogues: Vec<CatalogueItem>,
    pub filtered_indices: Vec<usize>,
    pub search_query: String,
    pub search_focused: bool,
    pub browse_state: ListState,
    pub selected_catalogue: Option<CatalogueItem>,

    // Info & Cover cache
    pub info_cache: HashMap<String, AnimeInfo>,
    pub cover_protocols: HashMap<String, Box<dyn StatefulProtocol>>,
    pub picker: Option<Picker>,
    pub pending_preview: Option<(String, String, Instant)>,
    pub pending_info_urls: HashMap<u64, String>,

    // Seasons & Episodes
    pub seasons: Vec<SeasonItem>,
    pub season_state: ListState,
    pub selected_season_idx: usize,

    pub episodes: Vec<EpisodeItem>,
    pub episode_state: ListState,
    pub selected_episode_idx: usize,
    pub download_checked: HashSet<usize>,

    // Planning
    pub planning_days: Vec<PlanningDayItem>,
    pub planning_rows: Vec<PlanningRow>,
    pub planning_state: ListState,

    // History
    pub history_tab: HistoryTab,
    pub history_local: Vec<HistoryEntry>,
    pub history_anilist: Vec<HistoryEntry>,
    pub history_query: String,
    pub history_search_focused: bool,
    pub history_state: ListState,

    // Settings
    pub settings_index: usize,

    // Modals & status
    pub after_play: Option<AfterPlayState>,
    pub modal_message: Option<(String, String, bool)>, // (title, body, is_error)
    pub loading_label: Option<String>,
    pub pending: HashMap<u64, PendingAction>,
    pub tick: usize,
    pub should_quit: bool,
}

impl AppState {
    pub fn new(picker: Option<Picker>) -> Self {
        let mut browse_state = ListState::default();
        browse_state.select(Some(0));
        Self {
            version: "2.0.4".to_string(),
            player: "MPV".to_string(),
            language: "VOSTFR".to_string(),
            screen: Screen::Home,
            home_index: 0,
            catalogues: Vec::new(),
            filtered_indices: Vec::new(),
            search_query: String::new(),
            search_focused: true,
            browse_state,
            selected_catalogue: None,
            info_cache: HashMap::new(),
            cover_protocols: HashMap::new(),
            picker,
            pending_preview: None,
            pending_info_urls: HashMap::new(),
            seasons: Vec::new(),
            season_state: ListState::default(),
            selected_season_idx: 0,
            episodes: Vec::new(),
            episode_state: ListState::default(),
            selected_episode_idx: 0,
            download_checked: HashSet::new(),
            planning_days: Vec::new(),
            planning_rows: Vec::new(),
            planning_state: ListState::default(),
            history_tab: HistoryTab::Local,
            history_local: Vec::new(),
            history_anilist: Vec::new(),
            history_query: String::new(),
            history_search_focused: false,
            history_state: ListState::default(),
            settings_index: 0,
            after_play: None,
            modal_message: None,
            loading_label: Some("Initialisation...".to_string()),
            pending: HashMap::new(),
            tick: 0,
            should_quit: false,
        }
    }

    pub fn apply_catalogue_filter(&mut self) {
        let q = self.search_query.trim().to_lowercase();
        let terms: Vec<&str> = q.split_whitespace().collect();
        self.filtered_indices = self
            .catalogues
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                if terms.is_empty() {
                    return true;
                }
                let name = c.name.to_lowercase();
                terms.iter().all(|t| name.contains(t))
            })
            .map(|(i, _)| i)
            .collect();

        if self.filtered_indices.is_empty() {
            self.browse_state.select(None);
        } else {
            let cur = self.browse_state.selected().unwrap_or(0);
            self.browse_state
                .select(Some(cur.min(self.filtered_indices.len() - 1)));
        }
    }

    pub fn current_browse_catalogue(&self) -> Option<&CatalogueItem> {
        let idx = self.browse_state.selected()?;
        let real = *self.filtered_indices.get(idx)?;
        self.catalogues.get(real)
    }

    pub fn current_planning_entry(&self) -> Option<&PlanningEntryItem> {
        let idx = self.planning_state.selected()?;
        match self.planning_rows.get(idx)? {
            PlanningRow::Entry { day_idx, entry_idx } => {
                self.planning_days.get(*day_idx)?.entries.get(*entry_idx)
            }
            PlanningRow::DayHeader { .. } => None,
        }
    }

    pub fn filtered_history(&self) -> Vec<&HistoryEntry> {
        let list = match self.history_tab {
            HistoryTab::Local => &self.history_local,
            HistoryTab::AniList => &self.history_anilist,
        };
        let q = self.history_query.trim().to_lowercase();
        list.iter()
            .filter(|e| q.is_empty() || e.anime.to_lowercase().contains(&q))
            .collect()
    }

    pub fn ensure_cover_protocol(&mut self, path: &str) {
        if path.is_empty() || self.cover_protocols.contains_key(path) {
            return;
        }
        let Some(picker) = self.picker.as_mut() else {
            return;
        };
        if let Ok(reader) = image::ImageReader::open(path) {
            if let Ok(guessed) = reader.with_guessed_format() {
                if let Ok(dyn_img) = guessed.decode() {
                    let proto = picker.new_resize_protocol(dyn_img);
                    self.cover_protocols.insert(path.to_string(), proto);
                }
            }
        }
    }
}
