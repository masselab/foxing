use crate::components::auth_modal::AuthModal;
use crate::components::device_picker_modal::DevicePickerModal;
use crate::components::book_grid::BookGrid;
use crate::components::search_bar::SearchBar;
use crate::i18n::Language;
use domain::BookSummary;
use leptos::prelude::*;

fn encode_url_param(val: &str) -> String {
    val.chars()
        .map(|c| match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' | '.' | '~' => c.to_string(),
            ' ' => "+".to_string(),
            _ => format!("%{:02X}", c as u32),
        })
        .collect()
}

fn make_catalog_url(q: Option<&str>, format: Option<&str>, sort: Option<&str>) -> String {
    let mut params = Vec::new();
    if let Some(q_val) = q.filter(|s| !s.trim().is_empty()) {
        params.push(format!("q={}", encode_url_param(q_val)));
    }
    if let Some(f_val) = format.filter(|s| !s.trim().is_empty() && *s != "all") {
        params.push(format!("format={f_val}"));
    }
    if let Some(s_val) = sort.filter(|s| !s.trim().is_empty() && *s != "recent") {
        params.push(format!("sort={s_val}"));
    }
    if params.is_empty() {
        "/".to_string()
    } else {
        format!("/?{}", params.join("&"))
    }
}

#[component]
pub fn AppLayout(
    books: Vec<BookSummary>,
    #[prop(default = None)] query: Option<String>,
    #[prop(default = None)] current_format: Option<String>,
    #[prop(default = None)] current_sort: Option<String>,
    #[prop(default = Language::Fr)] lang: Language,
) -> impl IntoView {
    let active_format = current_format.as_deref().unwrap_or("all");
    let active_sort = current_sort.as_deref().unwrap_or("recent");

    let url_all = make_catalog_url(query.as_deref(), None, current_sort.as_deref());
    let url_epub = make_catalog_url(query.as_deref(), Some("epub"), current_sort.as_deref());
    let url_pdf = make_catalog_url(query.as_deref(), Some("pdf"), current_sort.as_deref());

    let class_all = if active_format == "all" || active_format.is_empty() {
        "chip active"
    } else {
        "chip"
    };
    let class_epub = if active_format == "epub" {
        "chip active"
    } else {
        "chip"
    };
    let class_pdf = if active_format == "pdf" {
        "chip active"
    } else {
        "chip"
    };

    let label_all_text = lang.filter_all();
    let label_all = if active_format == "all" || active_format.is_empty() {
        format!("✓ {label_all_text}")
    } else {
        label_all_text.to_string()
    };
    let label_epub = if active_format == "epub" {
        "✓ EPUB"
    } else {
        "EPUB"
    };
    let label_pdf = if active_format == "pdf" {
        "✓ PDF"
    } else {
        "PDF"
    };

    let sort_url_recent = make_catalog_url(query.as_deref(), current_format.as_deref(), Some("recent"));
    let sort_url_title_asc = make_catalog_url(query.as_deref(), current_format.as_deref(), Some("title_asc"));
    let sort_url_title_desc = make_catalog_url(query.as_deref(), current_format.as_deref(), Some("title_desc"));
    let sort_url_author_asc = make_catalog_url(query.as_deref(), current_format.as_deref(), Some("author_asc"));

    let page_title = if lang == Language::Fr {
        "Bibliothèque d'Ebooks • Material Design 3"
    } else {
        "Ebook Library • Material Design 3"
    };

    view! {
        <html lang={lang.as_str()}>
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1.0" />
                <title>{page_title}</title>
                <script>
                    {r#"
                    (function() {
                        var t = localStorage.getItem('calibre-theme') || 'dark';
                        if (t !== 'dark') {
                            document.documentElement.setAttribute('data-theme', t);
                        }
                    })();
                    "#}
                </script>
                <style>
                    {r#"
                    :root {
                        --md-sys-color-primary: #a8c7fa;
                        --md-sys-color-on-primary: #083063;
                        --md-sys-color-primary-container: #23477b;
                        --md-sys-color-on-primary-container: #d3e3fd;
                        --md-sys-color-surface: #111318;
                        --md-sys-color-surface-dim: #111318;
                        --md-sys-color-surface-bright: #37393e;
                        --md-sys-color-surface-container-lowest: #0c0e13;
                        --md-sys-color-surface-container-low: #191c20;
                        --md-sys-color-surface-container: #1d2024;
                        --md-sys-color-surface-container-high: #282a2f;
                        --md-sys-color-surface-container-highest: #33353a;
                        --md-sys-color-on-surface: #e2e2e9;
                        --md-sys-color-on-surface-variant: #c4c6d0;
                        --md-sys-color-outline: #8e9099;
                        --md-sys-color-outline-variant: #44474f;
                        --md-sys-color-secondary-container: #33435c;
                        --md-sys-color-on-secondary-container: #d2e4ff;

                        --bg-primary: var(--md-sys-color-surface);
                        --bg-surface: var(--md-sys-color-surface-container-low);
                        --bg-surface-elevated: var(--md-sys-color-surface-container-high);
                        --bg-card: var(--md-sys-color-surface-container);
                        --text-primary: var(--md-sys-color-on-surface);
                        --text-secondary: var(--md-sys-color-on-surface-variant);
                        --text-muted: var(--md-sys-color-outline);
                        --accent: var(--md-sys-color-primary);
                        --accent-hover: #b8d3ff;
                        --accent-subtle: rgba(168, 199, 250, 0.14);
                        --accent-border: rgba(168, 199, 250, 0.32);
                        --border-subtle: var(--md-sys-color-outline-variant);
                        --border-default: var(--md-sys-color-outline);
                        --border-focus: var(--md-sys-color-primary);

                        --md-sys-shape-corner-extra-small: 4px;
                        --md-sys-shape-corner-small: 8px;
                        --md-sys-shape-corner-medium: 12px;
                        --md-sys-shape-corner-large: 16px;
                        --md-sys-shape-corner-extra-large: 28px;
                        --md-sys-shape-corner-full: 9999px;

                        --radius-xs: var(--md-sys-shape-corner-extra-small);
                        --radius-sm: var(--md-sys-shape-corner-small);
                        --radius-md: var(--md-sys-shape-corner-medium);
                        --radius-lg: var(--md-sys-shape-corner-large);
                        --radius-xl: var(--md-sys-shape-corner-extra-large);
                        --radius-full: var(--md-sys-shape-corner-full);

                        --elevation-1: 0 1px 3px 1px rgba(0, 0, 0, 0.15), 0 1px 2px 0 rgba(0, 0, 0, 0.3);
                        --elevation-2: 0 2px 6px 2px rgba(0, 0, 0, 0.15), 0 1px 2px 0 rgba(0, 0, 0, 0.3);
                        --elevation-3: 0 4px 8px 3px rgba(0, 0, 0, 0.15), 0 1px 3px 0 rgba(0, 0, 0, 0.3);

                        --font: Roboto, Inter, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
                    }
                    [data-theme="light"] {
                        --md-sys-color-primary: #005fb0;
                        --md-sys-color-on-primary: #ffffff;
                        --md-sys-color-primary-container: #d4e3ff;
                        --md-sys-color-on-primary-container: #001c3b;
                        --md-sys-color-surface: #fdfbf7;
                        --md-sys-color-surface-dim: #ded8cf;
                        --md-sys-color-surface-bright: #ffffff;
                        --md-sys-color-surface-container-lowest: #ffffff;
                        --md-sys-color-surface-container-low: #f7f3eb;
                        --md-sys-color-surface-container: #f1ede3;
                        --md-sys-color-surface-container-high: #eae5db;
                        --md-sys-color-surface-container-highest: #e4dfd5;
                        --md-sys-color-on-surface: #1d1b16;
                        --md-sys-color-on-surface-variant: #45474d;
                        --md-sys-color-outline: #75777e;
                        --md-sys-color-outline-variant: #c5c6d0;
                        --md-sys-color-secondary-container: #d9e3f8;
                        --md-sys-color-on-secondary-container: #101c2b;
                        --accent-hover: #004d91;
                        --accent-subtle: rgba(0, 95, 176, 0.12);
                        --accent-border: rgba(0, 95, 176, 0.28);
                    }
                    [data-theme="black"] {
                        --md-sys-color-primary: #a8c7fa;
                        --md-sys-color-on-primary: #000000;
                        --md-sys-color-primary-container: #162a45;
                        --md-sys-color-on-primary-container: #d3e3fd;
                        --md-sys-color-surface: #000000;
                        --md-sys-color-surface-dim: #000000;
                        --md-sys-color-surface-bright: #202020;
                        --md-sys-color-surface-container-lowest: #000000;
                        --md-sys-color-surface-container-low: #080808;
                        --md-sys-color-surface-container: #121212;
                        --md-sys-color-surface-container-high: #1a1a1a;
                        --md-sys-color-surface-container-highest: #242424;
                        --md-sys-color-on-surface: #f0f0f0;
                        --md-sys-color-on-surface-variant: #b0b0b0;
                        --md-sys-color-outline: #606060;
                        --md-sys-color-outline-variant: #282828;
                        --md-sys-color-secondary-container: #1e2838;
                        --md-sys-color-on-secondary-container: #d2e4ff;
                    }
                    * { box-sizing: border-box; margin: 0; padding: 0; }
                    body {
                        background-color: var(--md-sys-color-surface);
                        color: var(--md-sys-color-on-surface);
                        font-family: var(--font);
                        line-height: 1.5;
                        padding: 1.5rem;
                        -webkit-font-smoothing: antialiased;
                        min-height: 100vh;
                        display: flex;
                        flex-direction: column;
                    }
                    button:focus-visible,
                    input:focus-visible,
                    select:focus-visible,
                    a:focus-visible {
                        outline: 2px solid var(--md-sys-color-primary);
                        outline-offset: 2px;
                    }
                    .container {
                        max-width: 1240px;
                        margin: 0 auto;
                        width: 100%;
                        display: flex;
                        flex-direction: column;
                        flex: 1;
                    }
                    header {
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        gap: 1.5rem;
                        padding-bottom: 1.25rem;
                        border-bottom: 1px solid var(--md-sys-color-outline-variant);
                        margin-bottom: 1.75rem;
                        flex-wrap: wrap;
                    }
                    .brand-row {
                        display: flex;
                        align-items: center;
                    }
                    .brand-link {
                        text-decoration: none;
                        color: inherit;
                    }
                    .brand {
                        font-size: 1.45rem;
                        font-weight: 800;
                        color: var(--md-sys-color-on-surface);
                        letter-spacing: -0.025em;
                        display: flex;
                        align-items: center;
                        gap: 0.5rem;
                    }
                    .header-center {
                        flex: 1;
                        max-width: 500px;
                        min-width: 240px;
                    }
                    .header-actions {
                        display: flex;
                        align-items: center;
                        gap: 0.75rem;
                        flex-wrap: wrap;
                    }
                    .btn {
                        display: inline-flex;
                        align-items: center;
                        justify-content: center;
                        gap: 0.5rem;
                        font-family: inherit;
                        font-size: 0.875rem;
                        font-weight: 600;
                        line-height: 1;
                        border-radius: var(--md-sys-shape-corner-full);
                        min-height: 44px;
                        padding: 0.625rem 1.35rem;
                        cursor: pointer;
                        text-decoration: none;
                        border: 1px solid transparent;
                        transition: all 0.2s cubic-bezier(0.2, 0, 0, 1);
                        white-space: nowrap;
                    }
                    .btn-primary {
                        background: var(--md-sys-color-primary);
                        color: var(--md-sys-color-on-primary);
                        border-color: var(--md-sys-color-primary);
                        box-shadow: var(--elevation-1);
                    }
                    .btn-primary:hover {
                        background: var(--accent-hover);
                        border-color: var(--accent-hover);
                        box-shadow: var(--elevation-2);
                        transform: translateY(-1px);
                    }
                    .btn-secondary {
                        background: var(--md-sys-color-secondary-container);
                        color: var(--md-sys-color-on-secondary-container);
                        border-color: transparent;
                    }
                    .btn-secondary:hover {
                        background: var(--md-sys-color-primary-container);
                        color: var(--md-sys-color-on-primary-container);
                    }
                    .btn-ghost {
                        background: var(--md-sys-color-surface-container-high);
                        color: var(--md-sys-color-on-surface);
                        border-color: var(--md-sys-color-outline-variant);
                    }
                    .btn-ghost:hover {
                        border-color: var(--md-sys-color-primary);
                        color: var(--md-sys-color-primary);
                    }
                    .btn-sm {
                        min-height: 44px;
                        padding: 0.45rem 1rem;
                        font-size: 0.825rem;
                    }
                    .hidden-form {
                        display: none;
                    }
                    .dropzone-overlay {
                        position: fixed;
                        top: 0;
                        left: 0;
                        right: 0;
                        bottom: 0;
                        width: 100vw;
                        height: 100vh;
                        background: rgba(17, 19, 24, 0.88);
                        backdrop-filter: blur(10px);
                        -webkit-backdrop-filter: blur(10px);
                        z-index: 9999;
                        display: flex;
                        align-items: center;
                        justify-content: center;
                        padding: 2rem;
                    }
                    .dropzone-modal {
                        background: var(--md-sys-color-surface-container-high);
                        border: 2px dashed var(--md-sys-color-primary);
                        border-radius: var(--md-sys-shape-corner-extra-large);
                        padding: 3.5rem 2.5rem;
                        text-align: center;
                        display: flex;
                        flex-direction: column;
                        align-items: center;
                        gap: 1rem;
                        box-shadow: var(--elevation-3);
                        max-width: 520px;
                        width: 100%;
                    }
                    .dropzone-icon {
                        font-size: 3.5rem;
                        line-height: 1;
                    }
                    .dropzone-title {
                        font-size: 1.45rem;
                        font-weight: 700;
                        color: var(--md-sys-color-on-surface);
                        letter-spacing: -0.015em;
                    }
                    .dropzone-desc {
                        font-size: 0.95rem;
                        color: var(--md-sys-color-on-surface-variant);
                        max-width: 45ch;
                    }
                    .dropzone-pill {
                        display: inline-block;
                        padding: 0.4rem 1rem;
                        background: var(--md-sys-color-secondary-container);
                        border: 1px solid var(--accent-border);
                        color: var(--md-sys-color-on-secondary-container);
                        font-size: 0.825rem;
                        font-weight: 600;
                        border-radius: var(--md-sys-shape-corner-full);
                    }
                    .search-island {
                        width: 100%;
                    }
                    .search-form {
                        display: flex;
                        align-items: center;
                        width: 100%;
                        background: var(--md-sys-color-surface-container-high);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        border-radius: var(--md-sys-shape-corner-full);
                        overflow: hidden;
                        box-shadow: var(--elevation-1);
                        transition: border-color 0.2s, box-shadow 0.2s, background-color 0.2s;
                        padding-left: 1rem;
                    }
                    .search-form:focus-within {
                        background: var(--md-sys-color-surface-container-highest);
                        border-color: var(--md-sys-color-primary);
                        box-shadow: 0 0 0 3px var(--accent-subtle);
                    }
                    .search-icon {
                        font-size: 1rem;
                        color: var(--md-sys-color-on-surface-variant);
                        margin-right: 0.35rem;
                    }
                    .search-input {
                        flex: 1;
                        background: transparent;
                        border: none;
                        padding: 0.7rem 0.75rem;
                        color: var(--md-sys-color-on-surface);
                        font-size: 1rem;
                        font-family: inherit;
                        min-height: 44px;
                    }
                    .search-input:focus {
                        outline: none;
                    }
                    .btn-search-clear {
                        background: transparent;
                        border: none;
                        padding: 0 0.5rem;
                        cursor: pointer;
                        font-size: 0.9rem;
                        color: var(--md-sys-color-on-surface-variant);
                        min-height: 44px;
                        min-width: 44px;
                        align-items: center;
                        justify-content: center;
                        border-radius: var(--md-sys-shape-corner-full);
                        transition: color 0.15s, transform 0.15s;
                    }
                    .btn-search-clear:hover {
                        color: var(--md-sys-color-primary);
                        transform: scale(1.1);
                    }
                    .btn-search {
                        background: transparent;
                        border: none;
                        padding: 0 1rem;
                        cursor: pointer;
                        font-size: 1rem;
                        color: var(--md-sys-color-on-surface-variant);
                        min-height: 44px;
                        display: inline-flex;
                        align-items: center;
                        gap: 0.35rem;
                        transition: color 0.15s;
                    }
                    .btn-search:hover {
                        color: var(--md-sys-color-primary);
                    }
                    .kbd-hint {
                        display: inline-flex;
                        align-items: center;
                        justify-content: center;
                        font-size: 0.7rem;
                        font-family: inherit;
                        font-weight: 700;
                        color: var(--md-sys-color-outline);
                        background: var(--md-sys-color-surface-container-highest);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        border-radius: var(--md-sys-shape-corner-extra-small);
                        padding: 0.15rem 0.4rem;
                        min-width: 20px;
                        height: 20px;
                        line-height: 1;
                    }
                    .catalog-controls {
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        flex-wrap: wrap;
                        gap: 1rem;
                        margin-bottom: 2rem;
                        padding: 0.5rem 0.25rem;
                    }
                    .filter-group {
                        display: flex;
                        align-items: center;
                        gap: 0.75rem;
                        flex-wrap: wrap;
                    }
                    .filter-label, .sort-label {
                        font-size: 0.85rem;
                        color: var(--md-sys-color-on-surface-variant);
                        font-weight: 600;
                    }
                    .filter-chips {
                        display: inline-flex;
                        background: var(--md-sys-color-surface-container-low);
                        padding: 4px;
                        border-radius: var(--md-sys-shape-corner-full);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        gap: 4px;
                    }
                    .chip {
                        display: inline-flex;
                        align-items: center;
                        justify-content: center;
                        padding: 0.4rem 1.1rem;
                        border-radius: var(--md-sys-shape-corner-full);
                        font-size: 0.825rem;
                        font-weight: 600;
                        text-decoration: none;
                        color: var(--md-sys-color-on-surface-variant);
                        background: transparent;
                        border: 1px solid transparent;
                        transition: all 0.2s cubic-bezier(0.2, 0, 0, 1);
                        min-height: 36px;
                    }
                    .chip:hover {
                        color: var(--md-sys-color-on-surface);
                        background: var(--md-sys-color-surface-container-high);
                    }
                    .chip.active {
                        color: var(--md-sys-color-on-secondary-container);
                        background: var(--md-sys-color-secondary-container);
                        border-color: var(--accent-border);
                        font-weight: 700;
                        box-shadow: var(--elevation-1);
                    }
                    .sort-group {
                        display: flex;
                        align-items: center;
                        gap: 0.6rem;
                    }
                    .sort-select {
                        background: var(--md-sys-color-surface-container-high);
                        color: var(--md-sys-color-on-surface);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        border-radius: var(--md-sys-shape-corner-small);
                        padding: 0.45rem 1rem;
                        font-size: 0.85rem;
                        font-family: inherit;
                        font-weight: 500;
                        min-height: 44px;
                        cursor: pointer;
                        transition: border-color 0.2s, box-shadow 0.2s;
                    }
                    .sort-select:hover {
                        border-color: var(--md-sys-color-primary);
                    }
                    .sort-select:focus {
                        border-color: var(--md-sys-color-primary);
                        outline: none;
                        box-shadow: 0 0 0 2px var(--accent-subtle);
                    }
                    .catalog-section {
                        transition: opacity 0.15s ease-in-out;
                    }
                    .catalog-section.is-searching {
                        opacity: 0.5;
                        pointer-events: none;
                    }
                    .book-grid {
                        display: grid;
                        grid-template-columns: repeat(auto-fill, minmax(210px, 1fr));
                        gap: 1.5rem;
                    }
                    .book-card {
                        background: var(--md-sys-color-surface-container-low);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        border-radius: var(--md-sys-shape-corner-large);
                        overflow: hidden;
                        display: flex;
                        flex-direction: column;
                        box-shadow: var(--elevation-1);
                        transition: transform 0.2s cubic-bezier(0.2, 0, 0, 1), box-shadow 0.2s cubic-bezier(0.2, 0, 0, 1), background-color 0.2s;
                        padding: 0.75rem;
                        cursor: pointer;
                    }
                    .book-card:hover {
                        transform: translateY(-4px);
                        background: var(--md-sys-color-surface-container-high);
                        box-shadow: var(--elevation-2);
                        border-color: var(--md-sys-color-outline);
                    }
                    .cover-wrapper {
                        width: 100%;
                        aspect-ratio: 2 / 3;
                        max-height: 280px;
                        background: var(--md-sys-color-surface-container-lowest);
                        border-radius: var(--md-sys-shape-corner-medium);
                        display: flex;
                        align-items: center;
                        justify-content: center;
                        overflow: hidden;
                        margin-bottom: 0.75rem;
                        box-shadow: var(--elevation-1);
                    }
                    .book-cover {
                        width: 100%;
                        height: 100%;
                        object-fit: cover;
                        transition: transform 0.3s cubic-bezier(0.2, 0, 0, 1);
                    }
                    .book-card:hover .book-cover {
                        transform: scale(1.03);
                    }
                    .placeholder-cover {
                        display: flex;
                        flex-direction: column;
                        align-items: center;
                        gap: 0.5rem;
                        color: var(--md-sys-color-outline);
                    }
                    .placeholder-cover .icon { font-size: 3rem; }
                    .placeholder-cover .format-badge {
                        font-size: 0.7rem;
                        font-weight: 700;
                        background: var(--md-sys-color-surface-container-highest);
                        color: var(--md-sys-color-on-surface-variant);
                        padding: 0.2rem 0.5rem;
                        border-radius: var(--md-sys-shape-corner-extra-small);
                        letter-spacing: 0.05em;
                    }
                    .card-format-tags {
                        display: flex;
                        gap: 0.35rem;
                        margin-bottom: 0.4rem;
                    }
                    .card-format-tag {
                        font-size: 0.65rem;
                        font-weight: 700;
                        padding: 0.2rem 0.55rem;
                        border-radius: var(--md-sys-shape-corner-full);
                        background: var(--md-sys-color-secondary-container);
                        color: var(--md-sys-color-on-secondary-container);
                        border: 1px solid var(--accent-border);
                        letter-spacing: 0.04em;
                        text-transform: uppercase;
                    }
                    .book-details {
                        display: flex;
                        flex-direction: column;
                        flex: 1;
                    }
                    .book-title {
                        font-size: 0.95rem;
                        font-weight: 700;
                        line-height: 1.35;
                        margin-bottom: 0.25rem;
                        color: var(--md-sys-color-on-surface);
                        display: -webkit-box;
                        -webkit-line-clamp: 2;
                        -webkit-box-orient: vertical;
                        overflow: hidden;
                        min-height: 2.7em;
                        transition: color 0.15s;
                    }
                    .book-title:hover {
                        color: var(--md-sys-color-primary);
                    }
                    .book-author {
                        color: var(--md-sys-color-on-surface-variant);
                        font-size: 0.825rem;
                        font-weight: 500;
                        margin-bottom: 0.5rem;
                        white-space: nowrap;
                        overflow: hidden;
                        text-overflow: ellipsis;
                    }
                    .book-desc-preview {
                        font-size: 0.8rem;
                        color: var(--md-sys-color-outline);
                        line-height: 1.45;
                        margin-bottom: 0.75rem;
                        max-width: 65ch;
                        display: -webkit-box;
                        -webkit-line-clamp: 2;
                        -webkit-box-orient: vertical;
                        overflow: hidden;
                    }
                    .card-meta-row {
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        width: 100%;
                        margin-bottom: 0.25rem;
                    }
                    .btn-card-info {
                        background: transparent;
                        border: none;
                        color: var(--md-sys-color-on-surface-variant);
                        font-size: 0.95rem;
                        cursor: pointer;
                        padding: 0.25rem 0.4rem;
                        border-radius: var(--md-sys-shape-corner-full);
                        display: inline-flex;
                        align-items: center;
                        justify-content: center;
                        min-width: 36px;
                        min-height: 36px;
                        transition: color 0.15s, background-color 0.15s;
                    }
                    .btn-card-info:hover {
                        color: var(--md-sys-color-primary);
                        background-color: var(--md-sys-color-surface-container-highest);
                    }
                    .card-actions {
                        display: grid;
                        grid-template-columns: 1fr 1fr;
                        gap: 0.4rem;
                        width: 100%;
                        margin-top: auto;
                        padding-top: 0.5rem;
                        border-top: 1px solid var(--md-sys-color-outline-variant);
                    }
                    .card-actions-single {
                        grid-template-columns: 1fr;
                    }
                    .card-actions .btn {
                        min-width: 0;
                        width: 100%;
                        justify-content: center;
                        text-align: center;
                        padding: 0.45rem 0.5rem;
                        font-size: 0.8rem;
                        min-height: 44px;
                    }
                    .book-modal-dialog {
                        border: none;
                        border-radius: var(--md-sys-shape-corner-extra-large);
                        background: transparent;
                        padding: 0;
                        max-width: 680px;
                        width: 92%;
                        margin: auto;
                        box-shadow: var(--elevation-3);
                    }
                    .book-modal-dialog::backdrop {
                        background: rgba(12, 14, 19, 0.85);
                        backdrop-filter: blur(10px);
                    }
                    .device-select-option {
                        display: flex;
                        align-items: center;
                        gap: 0.85rem;
                        padding: 0.85rem 1rem;
                        border-radius: var(--md-sys-shape-corner-medium);
                        background: var(--md-sys-color-surface-container);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        cursor: pointer;
                        transition: border-color 0.2s, background-color 0.2s;
                    }
                    .device-select-option:hover {
                        background: var(--md-sys-color-surface-container-highest);
                        border-color: var(--md-sys-color-primary);
                    }
                    .device-select-option input[type="radio"] {
                        width: 20px;
                        height: 20px;
                        accent-color: var(--md-sys-color-primary);
                        cursor: pointer;
                    }
                    .device-select-info {
                        display: flex;
                        flex-direction: column;
                        gap: 0.2rem;
                        flex: 1;
                    }
                    .device-select-title-row {
                        display: flex;
                        align-items: center;
                        justify-content: space-between;
                        gap: 0.5rem;
                    }
                    .device-select-name {
                        font-weight: 700;
                        font-size: 0.95rem;
                        color: var(--md-sys-color-on-surface);
                    }
                    .device-select-email {
                        font-size: 0.85rem;
                        color: var(--md-sys-color-primary);
                        font-family: monospace;
                    }
                    .badge-kindle {
                        background: rgba(245, 158, 11, 0.2);
                        color: #fbbf24;
                        border: 1px solid rgba(245, 158, 11, 0.4);
                        font-size: 0.75rem;
                        padding: 0.15rem 0.5rem;
                        border-radius: var(--radius-full);
                        font-weight: 700;
                    }
                    .badge-kobo {
                        background: rgba(59, 130, 246, 0.2);
                        color: #93c5fd;
                        border: 1px solid rgba(59, 130, 246, 0.4);
                        font-size: 0.75rem;
                        padding: 0.15rem 0.5rem;
                        border-radius: var(--radius-full);
                        font-weight: 700;
                    }
                    .badge-generic {
                        background: var(--md-sys-color-surface-container-high);
                        color: var(--md-sys-color-on-surface-variant);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        font-size: 0.75rem;
                        padding: 0.15rem 0.5rem;
                        border-radius: var(--radius-full);
                        font-weight: 700;
                    }
                    .modal-card {
                        background: var(--md-sys-color-surface-container-high);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        border-radius: var(--md-sys-shape-corner-extra-large);
                        overflow: hidden;
                        color: var(--md-sys-color-on-surface);
                    }
                    .modal-header {
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        padding: 1.25rem 1.75rem;
                        border-bottom: 1px solid var(--md-sys-color-outline-variant);
                    }
                    .modal-title {
                        font-size: 1.35rem;
                        font-weight: 700;
                        color: var(--md-sys-color-on-surface);
                        margin: 0;
                        letter-spacing: -0.015em;
                    }
                    .btn-modal-close {
                        background: transparent;
                        border: none;
                        color: var(--md-sys-color-on-surface-variant);
                        font-size: 1rem;
                        cursor: pointer;
                        min-width: 44px;
                        min-height: 44px;
                        display: flex;
                        align-items: center;
                        gap: 0.4rem;
                        justify-content: center;
                        border-radius: var(--md-sys-shape-corner-full);
                        padding: 0.4rem 0.6rem;
                        transition: color 0.15s, background-color 0.15s;
                    }
                    .btn-modal-close:hover {
                        color: var(--md-sys-color-on-surface);
                        background-color: var(--md-sys-color-surface-container-highest);
                    }
                    .modal-body {
                        display: flex;
                        flex-direction: row;
                        gap: 1.5rem;
                        padding: 1.75rem;
                    }
                    .modal-media {
                        width: 170px;
                        flex-shrink: 0;
                    }
                    .modal-cover {
                        width: 100%;
                        height: 235px;
                        object-fit: cover;
                        border-radius: var(--md-sys-shape-corner-medium);
                        box-shadow: var(--elevation-2);
                    }
                    .modal-placeholder-cover {
                        width: 100%;
                        height: 235px;
                        background: var(--md-sys-color-surface-container-lowest);
                        border-radius: var(--md-sys-shape-corner-medium);
                        display: flex;
                        flex-direction: column;
                        align-items: center;
                        justify-content: center;
                        gap: 0.5rem;
                        color: var(--md-sys-color-outline);
                    }
                    .modal-placeholder-cover .icon { font-size: 3rem; }
                    .modal-info {
                        flex: 1;
                        display: flex;
                        flex-direction: column;
                    }
                    .modal-meta {
                        font-size: 0.875rem;
                        margin-bottom: 0.4rem;
                    }
                    .meta-label {
                        color: var(--md-sys-color-on-surface-variant);
                    }
                    .meta-value {
                        color: var(--md-sys-color-on-surface);
                        font-weight: 600;
                    }
                    .modal-synopsis {
                        margin-top: 0.85rem;
                        padding: 1rem;
                        background: var(--md-sys-color-surface-container);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        border-radius: var(--md-sys-shape-corner-medium);
                        max-height: 180px;
                        overflow-y: auto;
                    }
                    .modal-synopsis h4 {
                        font-size: 0.75rem;
                        color: var(--md-sys-color-primary);
                        margin-bottom: 0.4rem;
                        text-transform: uppercase;
                        letter-spacing: 0.05em;
                        font-weight: 700;
                    }
                    .synopsis-text {
                        font-size: 0.875rem;
                        line-height: 1.6;
                        color: var(--md-sys-color-on-surface-variant);
                        white-space: pre-line;
                        max-width: 65ch;
                    }
                    .modal-synopsis-empty p {
                        font-size: 0.85rem;
                        color: var(--md-sys-color-outline);
                        font-style: italic;
                    }
                    .modal-actions {
                        margin-top: 1.5rem;
                        display: flex;
                        gap: 0.75rem;
                        flex-wrap: wrap;
                    }
                    .btn-compress-modal, .btn-edit-toggle {
                        font-size: 0.85rem;
                        display: inline-flex;
                        align-items: center;
                        gap: 0.35rem;
                    }
                    .modal-edit-pane input, .modal-edit-pane textarea {
                        width: 100%;
                        border-radius: var(--md-sys-shape-corner-medium);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        background: var(--md-sys-color-surface-container);
                        color: var(--md-sys-color-on-surface);
                        padding: 0.6rem 0.85rem;
                        font-size: 1rem;
                        font-family: inherit;
                        transition: border-color 0.15s;
                    }
                    .modal-edit-pane input:focus, .modal-edit-pane textarea:focus {
                        border-color: var(--md-sys-color-primary);
                        outline: none;
                    }
                    .empty-state {
                        text-align: center;
                        padding: 4rem 1.5rem;
                        background: var(--md-sys-color-surface-container-low);
                        border: 1px dashed var(--md-sys-color-outline-variant);
                        border-radius: var(--md-sys-shape-corner-large);
                        box-shadow: var(--elevation-1);
                        display: flex;
                        flex-direction: column;
                        align-items: center;
                        gap: 0.75rem;
                        max-width: 540px;
                        margin: 2rem auto;
                    }
                    .empty-icon { font-size: 3.5rem; display: block; }
                    .empty-state h2 {
                        font-size: 1.35rem;
                        font-weight: 700;
                        color: var(--md-sys-color-on-surface);
                    }
                    .empty-state p {
                        color: var(--md-sys-color-on-surface-variant);
                        font-size: 0.95rem;
                        max-width: 50ch;
                    }
                    .empty-actions {
                        margin-top: 0.75rem;
                    }
                    @media (max-width: 640px) {
                        body {
                            padding: 0.75rem;
                        }
                        header {
                            flex-direction: column;
                            align-items: stretch;
                            gap: 0.85rem;
                            margin-bottom: 1.25rem;
                            padding-bottom: 1rem;
                        }
                        .brand {
                            justify-content: center;
                        }
                        .header-center {
                            max-width: 100%;
                            min-width: 100%;
                        }
                        .header-actions {
                            display: grid;
                            grid-template-columns: repeat(5, 1fr);
                            gap: 0.35rem;
                            width: 100%;
                        }
                        .btn-upload-trigger {
                            grid-column: 1 / -1;
                            width: 100%;
                            justify-content: center;
                            min-height: 48px;
                            font-size: 0.95rem;
                        }
                        .btn-settings {
                            min-height: 48px;
                            padding: 0.5rem 0.15rem;
                            font-size: 0.7rem;
                            flex-direction: column;
                            gap: 0.25rem;
                            justify-content: center;
                            border-radius: var(--md-sys-shape-corner-medium);
                            background: var(--md-sys-color-surface-container);
                            border: 1px solid var(--md-sys-color-outline-variant);
                            text-align: center;
                        }
                        .catalog-controls {
                            flex-direction: column;
                            align-items: stretch;
                            gap: 0.75rem;
                        }
                        .filter-group {
                            justify-content: space-between;
                        }
                        .filter-chips {
                            flex: 1;
                            justify-content: center;
                        }
                        .chip {
                            min-height: 44px;
                            padding: 0.5rem 1rem;
                        }
                        .sort-group {
                            justify-content: space-between;
                        }
                        .sort-select {
                            flex: 1;
                            min-height: 44px;
                        }
                        .book-grid {
                            grid-template-columns: repeat(2, minmax(0, 1fr));
                            gap: 0.75rem;
                        }
                        .cover-wrapper {
                            max-height: 200px;
                        }
                        .card-actions {
                            display: grid;
                            grid-template-columns: 1fr 1fr;
                            gap: 0.35rem;
                            width: 100%;
                            border-top: none;
                            padding-top: 0.35rem;
                            margin-top: auto;
                        }
                        .card-actions-single {
                            grid-template-columns: 1fr;
                        }
                        .card-actions .btn {
                            min-width: 0;
                            width: 100%;
                            padding: 0.4rem 0.35rem;
                            font-size: 0.75rem;
                            min-height: 44px;
                            justify-content: center;
                        }
                        .book-desc-preview {
                            display: none;
                        }
                        .btn {
                            min-height: 44px;
                        }
                        .book-modal-dialog {
                            width: 95%;
                            max-height: 92vh;
                            margin: auto;
                        }
                        .modal-card {
                            max-height: 92vh;
                            display: flex;
                            flex-direction: column;
                        }
                        .modal-header {
                            padding: 1rem 1.25rem;
                        }
                        .modal-body {
                            flex-direction: column;
                            align-items: center;
                            padding: 1rem 1.25rem;
                            overflow-y: auto;
                            -webkit-overflow-scrolling: touch;
                        }
                        .modal-media {
                            width: 120px;
                        }
                        .modal-cover, .modal-placeholder-cover {
                            height: 165px;
                        }
                        .modal-actions {
                            width: 100%;
                            margin-top: 1rem;
                        }
                        .modal-file-action-row {
                            width: 100%;
                            display: grid !important;
                            grid-template-columns: 1fr 1fr;
                            gap: 0.5rem;
                        }
                        .modal-file-action-row .btn {
                            min-height: 44px;
                            width: 100%;
                            justify-content: center;
                            font-size: 0.775rem;
                            padding: 0.45rem 0.25rem;
                        }
                        .modal-synopsis {
                            max-height: 140px;
                        }
                    }
                    @media (prefers-reduced-motion: reduce) {
                        * {
                            transition: none !important;
                            animation: none !important;
                        }
                        .book-card:hover {
                            transform: none;
                        }
                    }
                    footer {
                        text-align: center;
                        color: var(--md-sys-color-outline);
                        font-size: 0.85rem;
                        margin-top: auto;
                        padding-top: 2.5rem;
                        border-top: 1px solid var(--md-sys-color-outline-variant);
                    }
                    "#}
                </style>
            </head>
            <body>
                <div
                    id="upload-dropzone"
                    class="dropzone-overlay"
                    style="display: none;"
                    ondragover="event.preventDefault();"
                    ondragleave="if (event.target === this) this.style.display = 'none';"
                    ondrop="event.preventDefault(); this.style.display = 'none'; if (event.dataTransfer && event.dataTransfer.files.length > 0) { const inp = document.getElementById('hidden-file-input'); if (inp) { inp.files = event.dataTransfer.files; inp.form.submit(); } }"
                >
                    <div class="dropzone-modal">
                        <span class="dropzone-icon" aria-hidden="true">"📥"</span>
                        <h3 class="dropzone-title">{if lang == Language::Fr { "Déposez vos ebooks ici" } else { "Drop your ebooks here" }}</h3>
                        <p class="dropzone-desc">{if lang == Language::Fr { "Formats EPUB ou PDF acceptés • Importation automatique" } else { "EPUB or PDF formats accepted • Automatic import" }}</p>
                        <span class="dropzone-pill">{if lang == Language::Fr { "Relâchez pour ajouter à votre bibliothèque" } else { "Release to add to your library" }}</span>
                    </div>
                </div>
                <AuthModal lang=lang />
                <DevicePickerModal lang=lang />
                <div class="container">
                    <header>
                        <div class="brand-row">
                            <a href="/" class="brand-link" aria-label={if lang == Language::Fr { "Accueil Ebook Server" } else { "Ebook Server Home" }}>
                                <h1 class="brand">"📚 Ebook Server"</h1>
                            </a>
                        </div>
                        <div class="header-center">
                            <SearchBar initial_query=query.clone() lang=lang />
                        </div>
                        <div class="header-actions">
                            <form action="/api/books/upload" method="post" enctype="multipart/form-data" class="hidden-form">
                                <input
                                    type="file"
                                    id="hidden-file-input"
                                    name="file"
                                    accept=".epub,.pdf"
                                    required
                                    aria-label={if lang == Language::Fr { "Sélectionner un fichier ebook (EPUB ou PDF)" } else { "Select an ebook file (EPUB or PDF)" }}
                                    onchange="if (this.files && this.files.length > 0) this.form.submit()"
                                />
                            </form>
                            <button
                                type="button"
                                class="btn btn-primary btn-upload-trigger"
                                onclick="document.getElementById('hidden-file-input').click()"
                                aria-label={lang.add_book()}
                                title={if lang == Language::Fr { "Formats acceptés : EPUB, PDF" } else { "Accepted formats: EPUB, PDF" }}
                            >
                                <span aria-hidden="true">"＋"</span>
                                <span>{lang.add_book()}</span>
                            </button>
                            <a href="/settings/devices" class="btn btn-ghost btn-settings" aria-label={lang.settings()} title={lang.settings()}>
                                <span aria-hidden="true">"⚙️"</span>
                                <span>{lang.settings()}</span>
                            </a>
                            <a href="/opds" class="btn btn-ghost btn-settings" aria-label={lang.ereader_kindle()} title={lang.ereader_kindle()}>
                                <span aria-hidden="true">"📖"</span>
                                <span>{lang.ereader_kindle()}</span>
                            </a>
                            <button
                                type="button"
                                id="global-auth-btn"
                                class="btn btn-ghost btn-settings"
                                onclick="window.openAuthModal()"
                                aria-label={lang.login()}
                                title={lang.login()}
                            >
                                <span id="auth-btn-icon" aria-hidden="true">"👤"</span>
                                <span id="auth-btn-label">{lang.login()}</span>
                            </button>
                            <button
                                type="button"
                                id="global-theme-toggle"
                                class="btn btn-ghost btn-settings"
                                aria-label={lang.theme()}
                                title={lang.theme()}
                            >
                                <span id="theme-toggle-icon" aria-hidden="true">"🎨"</span>
                                <span id="theme-toggle-label">{lang.theme()}</span>
                            </button>
                            <a
                                href={format!("/set-language?lang={}&return_to=/", lang.toggle().as_str())}
                                class="btn btn-ghost btn-settings"
                                aria-label={if lang == Language::Fr { "Passer en Anglais" } else { "Switch to French" }}
                                title={if lang == Language::Fr { "Passer en Anglais" } else { "Switch to French" }}
                            >
                                <span aria-hidden="true">"🌐"</span>
                                <span>{lang.toggle_label()}</span>
                            </a>
                        </div>
                    </header>
                    <main>
                        <div class="catalog-controls">
                            <div class="filter-group" role="group" aria-label={lang.filter_format()}>
                                <span class="filter-label">{format!("{} :", lang.filter_format())}</span>
                                <div class="filter-chips">
                                    <a href={url_all} class={class_all} aria-label={lang.filter_all()}>{label_all}</a>
                                    <a href={url_epub} class={class_epub} aria-label="Format EPUB uniquement">{label_epub}</a>
                                    <a href={url_pdf} class={class_pdf} aria-label="Format PDF uniquement">{label_pdf}</a>
                                </div>
                            </div>
                            <div class="sort-group">
                                <label for="sort-select" class="sort-label">{format!("{} :", lang.sort_by())}</label>
                                <select
                                    id="sort-select"
                                    class="sort-select"
                                    aria-label={lang.sort_by()}
                                    onchange="window.location.href = this.value"
                                >
                                    <option value={sort_url_recent} selected={active_sort == "recent"}>{lang.sort_recent()}</option>
                                    <option value={sort_url_title_asc} selected={active_sort == "title_asc"}>{lang.sort_title_asc()}</option>
                                    <option value={sort_url_title_desc} selected={active_sort == "title_desc"}>{lang.sort_title_desc()}</option>
                                    <option value={sort_url_author_asc} selected={active_sort == "author_asc"}>{lang.sort_author_asc()}</option>
                                </select>
                            </div>
                        </div>
                        <BookGrid books=books query=query format_filter=current_format lang=lang />
                    </main>
                    <footer>
                        <p>{lang.footer_text()}</p>
                    </footer>
                </div>
                <script>
                    {format!("window.__CALIBRE_LANG__ = '{}';", lang.as_str())}
                </script>
                <script>
                    {r#"
                    (function() {
                        var dz = document.getElementById('upload-dropzone');
                        var counter = 0;
                        window.addEventListener('dragenter', function(e) {
                            e.preventDefault();
                            counter++;
                            if (dz) dz.style.display = 'flex';
                        });
                        window.addEventListener('dragover', function(e) {
                            e.preventDefault();
                        });
                        window.addEventListener('dragleave', function(e) {
                            e.preventDefault();
                            counter--;
                            if (counter <= 0 && dz) {
                                counter = 0;
                                dz.style.display = 'none';
                            }
                        });
                        window.addEventListener('drop', function(e) {
                            e.preventDefault();
                            counter = 0;
                            if (dz) dz.style.display = 'none';
                            if (e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files.length > 0) {
                                var inp = document.getElementById('hidden-file-input');
                                if (inp) {
                                    inp.files = e.dataTransfer.files;
                                    inp.form.submit();
                                }
                            }
                        });
                    })();

                    (function() {
                        var searchInput = document.getElementById('search-input');
                        var clearBtn = document.getElementById('search-clear-btn');
                        var catalogSection = document.getElementById('catalog-section');
                        if (!searchInput || !catalogSection) return;

                        var debounceTimer = null;
                        var abortController = null;

                        function escapeHtml(str) {
                            if (!str) return '';
                            return String(str)
                                .replace(/&/g, '&amp;')
                                .replace(/</g, '&lt;')
                                .replace(/>/g, '&gt;')
                                .replace(/"/g, '&quot;')
                                .replace(/'/g, '&#39;');
                        }

                        function formatDate(isoStr) {
                            if (!isoStr) return '';
                            var d = new Date(isoStr);
                            if (isNaN(d.getTime())) return '';
                            var dd = String(d.getDate()).padStart(2, '0');
                            var mm = String(d.getMonth() + 1).padStart(2, '0');
                            var yyyy = d.getFullYear();
                            return dd + '/' + mm + '/' + yyyy;
                        }

                        function renderBookCard(book) {
                            var isEn = window.__CALIBRE_LANG__ === 'en';
                            var modalId = 'modal-' + book.id;
                            var title = escapeHtml(book.title);
                            var author = escapeHtml(book.author_name);
                            var desc = book.description ? escapeHtml(book.description) : null;
                            var descPreview = '';
                            if (desc) {
                                var truncated = desc.length > 100 ? desc.slice(0, 100) + '…' : desc;
                                descPreview = '<p class="book-desc-preview" title="' + desc + '">' + truncated + '</p>';
                            }

                            var coverHtml = '';
                            if (book.cover_path) {
                                coverHtml = '<img src="/api/covers/' + book.id + '" alt="' + title + '" class="book-cover" loading="lazy" />';
                            } else {
                                coverHtml = '<div class="placeholder-cover"><span class="icon" aria-hidden="true">📖</span><span class="format-badge">EBOOK</span></div>';
                            }

                            var modalCoverHtml = '';
                            if (book.cover_path) {
                                modalCoverHtml = '<img src="/api/covers/' + book.id + '" alt="' + (isEn ? 'Cover of ' : 'Couverture de ') + title + '" class="modal-cover" loading="lazy" />';
                            } else {
                                modalCoverHtml = '<div class="modal-placeholder-cover"><span class="icon" aria-hidden="true">📖</span><span class="format-badge">EBOOK</span></div>';
                            }

                            var formatBadges = '';
                            var modalActionLinks = '';

                            for (var i = 0; i < book.file_ids.length; i++) {
                                var fileId = book.file_ids[i];
                                var format = book.formats[i] || 'EBOOK';
                                formatBadges += '<span class="card-format-tag">' + format + '</span>';
                                modalActionLinks += '<div class="modal-file-action-row" style="display: flex; gap: 0.5rem; flex-wrap: wrap; align-items: center;">' +
                                    '<a href="/reader/' + fileId + '" class="btn btn-primary btn-read-modal" aria-label="' + (isEn ? 'Read ' : 'Lire ') + title + '"><span aria-hidden="true">📖 </span>' + (isEn ? 'Read (' : 'Lire (') + format + ')</a>' +
                                    '<a href="/api/books/' + fileId + '/download" class="btn btn-ghost btn-download-modal" download aria-label="' + (isEn ? 'Download ' : 'Télécharger ') + title + ' (' + format + ')"><span aria-hidden="true">📥 </span>' + (isEn ? 'Download (' : 'Télécharger (') + format + ')</a>' +
                                    '<button type="button" class="btn btn-ghost btn-sm btn-compress-modal" onclick="compressBookFile(\'' + fileId + '\', this)" title="' + (isEn ? 'Optimize and reduce size' : 'Optimiser et réduire la taille') + '"><span aria-hidden="true">🗜️ </span>' + (isEn ? 'Optimize' : 'Optimiser') + '</button>' +
                                    '<button type="button" class="btn btn-ghost btn-sm btn-send-modal" onclick="sendBookToDevice(\'' + fileId + '\', \'' + title.replace(/'/g, "\\'") + '\', this)" title="' + (isEn ? 'Send to e-reader' : 'Envoyer vers une liseuse') + '"><span aria-hidden="true">📱 </span>' + (isEn ? 'E-reader' : 'Liseuse') + '</button>' +
                                    '</div>';
                            }

                            var primaryFileId = book.file_ids && book.file_ids.length > 0 ? book.file_ids[0] : null;
                            var primaryFormat = book.formats && book.formats.length > 0 ? book.formats[0] : 'EBOOK';
                            var cardActionRow = '';
                            if (primaryFileId) {
                                cardActionRow = '<div class="card-actions">' +
                                    '<a href="/reader/' + primaryFileId + '" class="btn btn-secondary btn-sm btn-read" aria-label="' + (isEn ? 'Read ' : 'Lire ') + title + '"><span aria-hidden="true">📖 </span>' + (isEn ? 'Read' : 'Lire') + '</a>' +
                                    '<a href="/api/books/' + primaryFileId + '/download" class="btn btn-secondary btn-sm btn-download" download aria-label="' + (isEn ? 'Download ' : 'Télécharger ') + title + ' (' + primaryFormat + ')"><span aria-hidden="true">📥 </span>' + primaryFormat + '</a>' +
                                    '</div>';
                            } else {
                                cardActionRow = '<div class="card-actions card-actions-single">' +
                                    '<button type="button" class="btn btn-ghost btn-sm btn-details" onclick="' + modalScript + '" aria-label="' + (isEn ? 'Details of ' : 'Voir les détails de ') + title + '"><span aria-hidden="true">ℹ️ </span>' + (isEn ? 'Details' : 'Détails') + '</button>' +
                                    '</div>';
                            }

                            var modalDescHtml = '';
                            if (desc) {
                                modalDescHtml = '<div class="modal-synopsis"><h4>' + (isEn ? 'Synopsis' : 'Résumé') + '</h4><p class="synopsis-text">' + desc + '</p></div>';
                            } else {
                                modalDescHtml = '<div class="modal-synopsis modal-synopsis-empty"><p>' + (isEn ? 'No synopsis available.' : 'Aucun résumé disponible pour cet ebook.') + '</p></div>';
                            }

                            var dateStr = formatDate(book.created_at);
                            var modalScript = "document.getElementById('" + modalId + "').showModal()";
                            var closeScript = "document.getElementById('" + modalId + "').close()";

                            return '<article class="book-card" data-book-id="' + book.id + '">' +
                                '<div class="cover-wrapper" onclick="' + modalScript + '" style="cursor: pointer;">' + coverHtml + '</div>' +
                                '<div class="book-details">' +
                                    '<div class="card-meta-row">' +
                                        '<div class="card-format-tags">' + formatBadges + '</div>' +
                                        '<button type="button" class="btn-card-info" onclick="' + modalScript + '" aria-label="' + (isEn ? 'Details of ' : 'Voir la fiche détaillée de ') + title + '" title="' + (isEn ? 'Details' : 'Voir la fiche détaillée') + '"><span aria-hidden="true">ℹ️</span></button>' +
                                    '</div>' +
                                    '<h3 class="book-title" title="' + title + '" onclick="' + modalScript + '" style="cursor: pointer;">' + title + '</h3>' +
                                    '<p class="book-author">' + author + '</p>' +
                                    descPreview +
                                    cardActionRow +
                                '</div>' +
                                '<dialog id="' + modalId + '" class="book-modal-dialog" onclick="if (event.target === this) this.close()">' +
                                    '<div class="modal-card">' +
                                        '<div class="modal-header">' +
                                            '<h3 class="modal-title">' + title + '</h3>' +
                                            '<div class="modal-header-actions" style="display: flex; align-items: center; gap: 0.5rem;">' +
                                                '<button type="button" class="btn btn-ghost btn-sm btn-edit-toggle" onclick="toggleBookEdit(\'' + book.id + '\')" aria-label="' + (isEn ? 'Edit metadata' : 'Modifier les métadonnées') + '" title="' + (isEn ? 'Edit' : 'Modifier') + '"><span aria-hidden="true">✏️ </span>' + (isEn ? 'Edit' : 'Éditer') + '</button>' +
                                                '<button type="button" class="btn-modal-close" onclick="' + closeScript + '" aria-label="' + (isEn ? 'Close' : 'Fermer') + '" title="' + (isEn ? 'Close (Esc)' : 'Fermer (Échap)') + '"><span aria-hidden="true">✕</span><kbd class="kbd-hint">' + (isEn ? 'Esc' : 'Échap') + '</kbd></button>' +
                                            '</div>' +
                                        '</div>' +
                                        '<div class="modal-body">' +
                                            '<div class="modal-media">' + modalCoverHtml + '</div>' +
                                            '<div class="modal-info">' +
                                                '<div id="modal-view-' + book.id + '" class="modal-view-pane">' +
                                                    '<p class="modal-meta"><span class="meta-label">' + (isEn ? 'Author : ' : 'Auteur : ') + '</span><span class="meta-value">' + author + '</span></p>' +
                                                    '<p class="modal-meta"><span class="meta-label">' + (isEn ? 'Added on : ' : 'Ajouté le : ') + '</span><span class="meta-value">' + dateStr + '</span></p>' +
                                                    modalDescHtml +
                                                    '<div class="modal-actions">' + modalActionLinks + '</div>' +
                                                '</div>' +
                                                '<div id="modal-edit-' + book.id + '" class="modal-edit-pane" style="display: none; flex-direction: column; gap: 0.85rem;">' +
                                                    '<div class="form-group" style="display: flex; flex-direction: column; gap: 0.35rem;"><label class="form-label" style="font-size: 0.875rem; font-weight: 600; color: var(--md-sys-color-on-surface-variant);">' + (isEn ? 'Title :' : 'Titre :') + '</label><input type="text" id="edit-title-' + book.id + '" value="' + title + '" class="search-input" style="width: 100%; border-radius: var(--md-sys-shape-corner-medium); border: 1px solid var(--md-sys-color-outline-variant); background: var(--md-sys-color-surface-container); color: var(--md-sys-color-on-surface); padding: 0.6rem 0.85rem; font-size: 1rem;" required /></div>' +
                                                    '<div class="form-group" style="display: flex; flex-direction: column; gap: 0.35rem;"><label class="form-label" style="font-size: 0.875rem; font-weight: 600; color: var(--md-sys-color-on-surface-variant);">' + (isEn ? 'Author :' : 'Auteur :') + '</label><input type="text" id="edit-author-' + book.id + '" value="' + author + '" class="search-input" style="width: 100%; border-radius: var(--md-sys-shape-corner-medium); border: 1px solid var(--md-sys-color-outline-variant); background: var(--md-sys-color-surface-container); color: var(--md-sys-color-on-surface); padding: 0.6rem 0.85rem; font-size: 1rem;" required /></div>' +
                                                    '<div class="form-group" style="display: flex; flex-direction: column; gap: 0.35rem;"><label class="form-label" style="font-size: 0.875rem; font-weight: 600; color: var(--md-sys-color-on-surface-variant);">' + (isEn ? 'Synopsis :' : 'Résumé :') + '</label><textarea id="edit-desc-' + book.id + '" class="search-input" rows="4" style="width: 100%; border-radius: var(--md-sys-shape-corner-medium); border: 1px solid var(--md-sys-color-outline-variant); background: var(--md-sys-color-surface-container); color: var(--md-sys-color-on-surface); padding: 0.6rem 0.85rem; font-size: 1rem; resize: vertical;">' + (desc || '') + '</textarea></div>' +
                                                    '<div class="edit-actions" style="display: flex; gap: 0.75rem; align-items: center; margin-top: 0.5rem;"><button type="button" class="btn btn-primary" onclick="saveBookMetadata(\'' + book.id + '\')" style="min-height: 44px;"><span aria-hidden="true">💾 </span>' + (isEn ? 'Save' : 'Enregistrer') + '</button><button type="button" class="btn btn-ghost" onclick="toggleBookEdit(\'' + book.id + '\')" style="min-height: 44px;">' + (isEn ? 'Cancel' : 'Annuler') + '</button></div>' +
                                                '</div>' +
                                            '</div>' +
                                        '</div>' +
                                    '</div>' +
                                '</dialog>' +
                            '</article>';
                        }

                        function renderEmptyState(query, format) {
                            var isEn = window.__CALIBRE_LANG__ === 'en';
                            if (query && query.trim()) {
                                return '<div class="empty-state" role="status" aria-live="polite">' +
                                    '<span class="empty-icon" aria-hidden="true">🔍</span>' +
                                    '<h2>' + (isEn ? 'No results found' : 'Aucun résultat trouvé') + '</h2>' +
                                    '<p>' + (isEn ? ('No ebooks match your search "' + escapeHtml(query.trim()) + '".') : ('Aucun ebook ne correspond à votre recherche « ' + escapeHtml(query.trim()) + ' ».')) + '</p>' +
                                    '<div class="empty-actions">' +
                                        '<button type="button" class="btn btn-ghost btn-sm" id="reset-search-btn">' + (isEn ? 'Reset search' : 'Réinitialiser la recherche') + '</button>' +
                                    '</div>' +
                                '</div>';
                            } else if (format && format !== 'all') {
                                return '<div class="empty-state" role="status" aria-live="polite">' +
                                    '<span class="empty-icon" aria-hidden="true">📂</span>' +
                                    '<h2>' + (isEn ? 'No ebooks for this format' : 'Aucun ebook pour ce format') + '</h2>' +
                                    '<p>' + (isEn ? ('No books available in ' + escapeHtml(format.toUpperCase()) + ' format.') : ('Aucun livre n\'est actuellement disponible au format ' + escapeHtml(format.toUpperCase()) + '.')) + '</p>' +
                                    '<div class="empty-actions">' +
                                        '<a href="/" class="btn btn-ghost btn-sm">' + (isEn ? 'Show all formats' : 'Afficher tous les formats') + '</a>' +
                                    '</div>' +
                                '</div>';
                            } else {
                                return '<div class="empty-state" role="status" aria-live="polite">' +
                                    '<span class="empty-icon" aria-hidden="true">📚</span>' +
                                    '<h2>' + (isEn ? 'Your library is empty' : 'Votre bibliothèque est vide') + '</h2>' +
                                    '<p>' + (isEn ? 'Upload your first ebook (EPUB or PDF) above to get started.' : 'Téléversez votre premier ebook (EPUB ou PDF) ci-dessus pour démarrer.') + '</p>' +
                                    '<div class="empty-actions">' +
                                        '<button type="button" class="btn btn-primary" onclick="document.getElementById(\'hidden-file-input\').click()" aria-label="' + (isEn ? 'Add a book' : 'Ajouter un livre') + '"><span aria-hidden="true">＋</span>' + (isEn ? 'Add a book' : 'Ajouter un livre') + '</button>' +
                                    '</div>' +
                                '</div>';
                            }
                        }

                        function getParam(key) {
                            var params = new URLSearchParams(window.location.search);
                            return params.get(key) || '';
                        }

                        function updateUrl(q) {
                            var params = new URLSearchParams(window.location.search);
                            if (q && q.trim()) {
                                params.set('q', q.trim());
                            } else {
                                params.delete('q');
                            }
                            var newSearch = params.toString();
                            var newUrl = window.location.pathname + (newSearch ? '?' + newSearch : '');
                            window.history.replaceState(null, '', newUrl);

                            document.querySelectorAll('.filter-chips a').forEach(function(chip) {
                                try {
                                    var u = new URL(chip.href, window.location.origin);
                                    if (q && q.trim()) {
                                        u.searchParams.set('q', q.trim());
                                    } else {
                                        u.searchParams.delete('q');
                                    }
                                    chip.href = u.pathname + (u.searchParams.toString() ? '?' + u.searchParams.toString() : '');
                                } catch (e) {}
                            });

                            var select = document.getElementById('sort-select');
                            if (select) {
                                for (var i = 0; i < select.options.length; i++) {
                                    try {
                                        var opt = select.options[i];
                                        var u = new URL(opt.value, window.location.origin);
                                        if (q && q.trim()) {
                                            u.searchParams.set('q', q.trim());
                                        } else {
                                            u.searchParams.delete('q');
                                        }
                                        opt.value = u.pathname + (u.searchParams.toString() ? '?' + u.searchParams.toString() : '');
                                    } catch (e) {}
                                }
                            }
                        }

                        function executeSearch(query) {
                            if (abortController) {
                                abortController.abort();
                            }
                            abortController = new AbortController();

                            var format = getParam('format');
                            var sort = getParam('sort');
                            var apiUrl = '/api/books?';
                            var params = [];
                            if (query && query.trim()) params.push('q=' + encodeURIComponent(query.trim()));
                            if (format && format !== 'all') params.push('format=' + encodeURIComponent(format));
                            if (sort) params.push('sort=' + encodeURIComponent(sort));
                            apiUrl += params.join('&');

                            catalogSection.classList.add('is-searching');

                            fetch(apiUrl, { signal: abortController.signal })
                                .then(function(res) {
                                    if (!res.ok) throw new Error('Search failed');
                                    return res.json();
                                })
                                .then(function(books) {
                                    catalogSection.classList.remove('is-searching');
                                    if (!books || books.length === 0) {
                                        catalogSection.innerHTML = renderEmptyState(query, format);
                                        var resetBtn = document.getElementById('reset-search-btn');
                                        if (resetBtn) {
                                            resetBtn.addEventListener('click', function() {
                                                searchInput.value = '';
                                                if (clearBtn) clearBtn.style.display = 'none';
                                                updateUrl('');
                                                executeSearch('');
                                                searchInput.focus();
                                            });
                                        }
                                    } else {
                                        var html = '<div class="book-grid">';
                                        for (var i = 0; i < books.length; i++) {
                                            html += renderBookCard(books[i]);
                                        }
                                        html += '</div>';
                                        catalogSection.innerHTML = html;
                                    }
                                })
                                .catch(function(err) {
                                    if (err.name === 'AbortError') return;
                                    catalogSection.classList.remove('is-searching');
                                });
                        }

                        searchInput.addEventListener('input', function() {
                            var val = searchInput.value;
                            if (clearBtn) {
                                clearBtn.style.display = val.length > 0 ? 'inline-flex' : 'none';
                            }
                            clearTimeout(debounceTimer);
                            debounceTimer = setTimeout(function() {
                                updateUrl(val);
                                executeSearch(val);
                            }, 200);
                        });

                        searchInput.addEventListener('keydown', function(e) {
                            if (e.key === 'Escape') {
                                e.preventDefault();
                                if (searchInput.value) {
                                    searchInput.value = '';
                                    if (clearBtn) clearBtn.style.display = 'none';
                                    updateUrl('');
                                    executeSearch('');
                                } else {
                                    searchInput.blur();
                                }
                            }
                        });

                        if (clearBtn) {
                            clearBtn.addEventListener('click', function() {
                                searchInput.value = '';
                                clearBtn.style.display = 'none';
                                updateUrl('');
                                executeSearch('');
                                searchInput.focus();
                            });
                        }
                    })();

                    window.toggleBookEdit = function(bookId) {
                        var viewPane = document.getElementById('modal-view-' + bookId);
                        var editPane = document.getElementById('modal-edit-' + bookId);
                        if (!viewPane || !editPane) return;
                        if (editPane.style.display === 'none' || editPane.style.display === '') {
                            viewPane.style.display = 'none';
                            editPane.style.display = 'flex';
                            var inp = document.getElementById('edit-title-' + bookId);
                            if (inp) inp.focus();
                        } else {
                            editPane.style.display = 'none';
                            viewPane.style.display = 'block';
                        }
                    };

                    window.saveBookMetadata = function(bookId) {
                        var titleInp = document.getElementById('edit-title-' + bookId);
                        var authorInp = document.getElementById('edit-author-' + bookId);
                        var descInp = document.getElementById('edit-desc-' + bookId);
                        if (!titleInp || !authorInp) return;
                        var title = titleInp.value.trim();
                        var author = authorInp.value.trim();
                        var desc = descInp ? descInp.value.trim() : null;
                        if (!title) { alert('Le titre ne peut pas être vide.'); return; }
                        if (!author) { alert("L'auteur ne peut pas être vide."); return; }

                        fetch('/api/books/' + bookId, {
                            method: 'PATCH',
                            headers: { 'Content-Type': 'application/json' },
                            body: JSON.stringify({ title: title, author_name: author, description: desc || null })
                        })
                        .then(function(res) {
                            if (!res.ok) throw new Error('Erreur lors de la mise à jour des métadonnées');
                            return res.json();
                        })
                        .then(function(updated) {
                            var modalTitle = document.querySelector('#modal-' + bookId + ' .modal-title');
                            if (modalTitle) modalTitle.textContent = updated.title;
                            var modalAuthor = document.querySelector('#modal-view-' + bookId + ' .meta-value');
                            if (modalAuthor) modalAuthor.textContent = author;
                            var modalDesc = document.querySelector('#modal-view-' + bookId + ' .synopsis-text');
                            if (modalDesc) {
                                modalDesc.textContent = updated.description || 'Aucun résumé disponible.';
                            }
                            var card = document.querySelector('.book-card[data-book-id="' + bookId + '"]');
                            if (card) {
                                var cardTitle = card.querySelector('.book-title');
                                if (cardTitle) {
                                    cardTitle.textContent = updated.title;
                                    cardTitle.title = updated.title;
                                }
                                var cardAuthor = card.querySelector('.book-author');
                                if (cardAuthor) cardAuthor.textContent = author;
                                var cardDesc = card.querySelector('.book-desc-preview');
                                if (cardDesc && updated.description) {
                                    var trunc = updated.description.length > 100 ? updated.description.slice(0, 100) + '…' : updated.description;
                                    cardDesc.textContent = trunc;
                                    cardDesc.title = updated.description;
                                }
                            }
                            window.toggleBookEdit(bookId);
                        })
                        .catch(function(err) {
                            alert(err.message);
                        });
                    };

                    window.compressBookFile = function(fileId, btn) {
                        if (!btn) return;
                        var orig = btn.innerHTML;
                        btn.disabled = true;
                        btn.innerHTML = '<span aria-hidden="true">⏳ </span>Compression...';
                        fetch('/api/books/' + fileId + '/compress', { method: 'POST' })
                        .then(function(res) {
                            if (!res.ok) throw new Error('Erreur lors de la compression');
                            return res.json();
                        })
                        .then(function(summary) {
                            var saved = summary.bytes_saved;
                            var savedStr = saved > 1048576
                                ? (saved / 1048576).toFixed(1) + ' MB'
                                : saved > 1024
                                ? Math.round(saved / 1024) + ' KB'
                                : saved + ' B';
                            btn.innerHTML = '<span aria-hidden="true">✅ </span>-' + savedStr;
                            btn.style.color = '#86efac';
                        })
                        .catch(function(err) {
                            btn.disabled = false;
                            btn.innerHTML = orig;
                            alert(err.message);
                        });
                    };

                    var currentSendFileId = null;
                    var currentSendTitle = '';
                    var currentSendBtn = null;

                    window.sendBookToDevice = function(fileId, title, btn) {
                        currentSendFileId = fileId;
                        currentSendTitle = title || 'Ebook';
                        currentSendBtn = btn;

                        var dialog = document.getElementById('device-picker-dialog');
                        if (!dialog) return;

                        var bookTitleEl = document.getElementById('device-picker-book-title');
                        if (bookTitleEl) bookTitleEl.textContent = currentSendTitle;

                        var loadingEl = document.getElementById('device-picker-loading');
                        var contentEl = document.getElementById('device-picker-content');
                        var statusEl = document.getElementById('device-picker-status');

                        if (loadingEl) loadingEl.style.display = 'block';
                        if (contentEl) {
                            contentEl.style.display = 'none';
                            contentEl.innerHTML = '';
                        }
                        if (statusEl) statusEl.style.display = 'none';

                        dialog.showModal();

                        fetch('/api/devices')
                            .then(function(res) {
                                if (!res.ok) throw new Error('Impossible de charger les liseuses');
                                return res.json();
                            })
                            .then(function(devices) {
                                if (loadingEl) loadingEl.style.display = 'none';
                                if (!contentEl) return;
                                contentEl.style.display = 'flex';

                                if (devices && devices.length > 0) {
                                    var lastUsedEmail = localStorage.getItem('calibre-device-email') || '';
                                    var html = '<div style="display: flex; flex-direction: column; gap: 0.6rem;">';
                                    devices.forEach(function(dev, idx) {
                                        var isChecked = false;
                                        if (lastUsedEmail && dev.email === lastUsedEmail) {
                                            isChecked = true;
                                        } else if (!lastUsedEmail && idx === 0) {
                                            isChecked = true;
                                        }

                                        var badgeClass = dev.kind.toLowerCase() === 'kindle' ? 'badge-kindle' : (dev.kind.toLowerCase() === 'kobo' ? 'badge-kobo' : 'badge-generic');

                                        html += '<label class="device-select-option" style="min-height: 44px;">' +
                                            '<input type="radio" name="target_device_email" value="' + dev.email + '" ' + (isChecked ? 'checked' : '') + ' onchange="window.handleDeviceRadioChange(this.value)" />' +
                                            '<div class="device-select-info">' +
                                                '<div class="device-select-title-row">' +
                                                    '<span class="device-select-name">' + dev.name + '</span>' +
                                                    '<span class="' + badgeClass + '">' + dev.kind + '</span>' +
                                                '</div>' +
                                                '<span class="device-select-email">' + dev.email + '</span>' +
                                            '</div>' +
                                        '</label>';
                                    });

                                    html += '<label class="device-select-option" style="min-height: 44px;">' +
                                        '<input type="radio" name="target_device_email" value="__custom__" onchange="window.handleDeviceRadioChange(this.value)" />' +
                                        '<div class="device-select-info">' +
                                            '<span class="device-select-name">' + (isEn ? '✏️ Other email address...' : '✏️ Autre adresse e-mail...') + '</span>' +
                                        '</div>' +
                                    '</label>';

                                    html += '<div id="custom-email-wrapper" style="display: none; flex-direction: column; gap: 0.35rem; margin-top: 0.25rem;">' +
                                        '<input type="email" id="custom-device-email-input" class="form-control" placeholder="nom@kindle.com" style="min-height: 44px; font-size: 1rem;" />' +
                                    '</div>';

                                    html += '</div>';

                                    html += '<div style="display: flex; gap: 0.75rem; align-items: center; justify-content: space-between; margin-top: 0.5rem; flex-wrap: wrap;">' +
                                        '<a href="/settings/devices" class="btn btn-ghost" style="font-size: 0.8rem; min-height: 44px;">' + (isEn ? '⚙️ Manage e-readers' : '⚙️ Gérer les liseuses') + '</a>' +
                                        '<button type="button" id="btn-submit-send-device" class="btn btn-primary" style="min-height: 44px;" onclick="window.submitSendToDevice()">' +
                                            '<span aria-hidden="true">📤 </span>' + (isEn ? 'Send to e-reader' : 'Envoyer vers la liseuse') +
                                        '</button>' +
                                    '</div>';

                                    contentEl.innerHTML = html;
                                } else {
                                    var defaultEmail = localStorage.getItem('calibre-device-email') || '';
                                    var html = '<div class="empty-state-card" style="padding: 1.5rem; text-align: center;">' +
                                        '<span style="font-size: 2.2rem; display: block; margin-bottom: 0.5rem;" aria-hidden="true">📱</span>' +
                                        '<h4 style="margin-bottom: 0.35rem; color: var(--md-sys-color-on-surface);">' + (isEn ? 'No e-reader configured' : 'Aucune liseuse configurée') + '</h4>' +
                                        '<p style="font-size: 0.85rem; color: var(--md-sys-color-on-surface-variant); margin-bottom: 1.25rem;">' +
                                            (isEn ? 'Save your e-readers in Settings to send ebooks with one click.' : 'Enregistrez vos liseuses dans les Paramètres pour envoyer vos ebooks d\'un simple clic.') +
                                        '</p>' +
                                        '<a href="/settings/devices" class="btn btn-primary" style="margin-bottom: 1.25rem; min-height: 44px;">' + (isEn ? '⚙️ Configure e-readers' : '⚙️ Configurer mes liseuses') + '</a>' +
                                        '<div style="border-top: 1px solid var(--md-sys-color-outline-variant); padding-top: 1rem; text-align: left;">' +
                                            '<label for="one-off-device-email" style="display: block; font-size: 0.85rem; font-weight: 600; margin-bottom: 0.35rem;">' + (isEn ? 'Or one-time send to address:' : 'Ou envoi ponctuel vers une adresse :') + '</label>' +
                                            '<input type="email" id="one-off-device-email" value="' + defaultEmail + '" class="form-control" placeholder="votre_nom@kindle.com" style="min-height: 44px; font-size: 1rem; margin-bottom: 0.75rem;" />' +
                                            '<button type="button" id="btn-submit-send-device" class="btn btn-secondary" style="width: 100%; min-height: 44px;" onclick="window.submitSendToDevice(true)">' +
                                                '<span aria-hidden="true">📤 </span>' + (isEn ? 'Send to this address' : 'Envoyer à cette adresse') +
                                            '</button>' +
                                        '</div>' +
                                    '</div>';
                                    contentEl.innerHTML = html;
                                }
                            })
                            .catch(function(err) {
                                if (loadingEl) loadingEl.style.display = 'none';
                                if (contentEl) {
                                    contentEl.style.display = 'flex';
                                    contentEl.innerHTML = '<div style="color: #fca5a5; font-size: 0.9rem;">' + (isEn ? 'Error: ' : 'Erreur : ') + err.message + '</div>';
                                }
                            });
                    };

                    window.handleDeviceRadioChange = function(val) {
                        var customWrapper = document.getElementById('custom-email-wrapper');
                        if (!customWrapper) return;
                        if (val === '__custom__') {
                            customWrapper.style.display = 'flex';
                            var inp = document.getElementById('custom-device-email-input');
                            if (inp) inp.focus();
                        } else {
                            customWrapper.style.display = 'none';
                        }
                    };

                    window.submitSendToDevice = function(isOneOff) {
                        var isEn = window.__CALIBRE_LANG__ === 'en';
                        var email = '';
                        if (isOneOff) {
                            var inp = document.getElementById('one-off-device-email');
                            if (inp) email = inp.value.trim();
                        } else {
                            var checked = document.querySelector('input[name="target_device_email"]:checked');
                            if (!checked) return alert(isEn ? 'Please select an e-reader' : 'Veuillez sélectionner une liseuse');
                            if (checked.value === '__custom__') {
                                var customInp = document.getElementById('custom-device-email-input');
                                if (customInp) email = customInp.value.trim();
                            } else {
                                email = checked.value.trim();
                            }
                        }

                        if (!email) {
                            return alert(isEn ? 'Please enter a valid email address' : 'Veuillez renseigner une adresse email valide');
                        }

                        localStorage.setItem('calibre-device-email', email);

                        var btn = document.getElementById('btn-submit-send-device');
                        var statusEl = document.getElementById('device-picker-status');

                        if (btn) {
                            btn.disabled = true;
                            btn.innerHTML = '<span aria-hidden="true">⏳ </span>' + (isEn ? 'Sending...' : 'Envoi en cours...');
                        }
                        if (statusEl) {
                            statusEl.style.display = 'block';
                            statusEl.style.background = 'rgba(168, 199, 250, 0.15)';
                            statusEl.style.color = 'var(--md-sys-color-primary)';
                            statusEl.innerHTML = '<span aria-hidden="true">⏳ </span>' + (isEn ? ('Sending ebook to <strong>' + email + '</strong>...') : ('Envoi de l\'ebook vers <strong>' + email + '</strong>...'));
                        }

                        fetch('/api/books/' + currentSendFileId + '/send-to-device', {
                            method: 'POST',
                            headers: { 'Content-Type': 'application/json' },
                            body: JSON.stringify({ recipient_email: email })
                        })
                        .then(function(res) {
                            if (!res.ok) {
                                return res.text().then(function(t) { throw new Error(t || (isEn ? 'Error while sending' : 'Erreur lors de l\'envoi')); });
                            }
                            return res.json();
                        })
                        .then(function(summary) {
                            if (statusEl) {
                                statusEl.style.background = 'rgba(16, 185, 129, 0.15)';
                                statusEl.style.color = '#86efac';
                                statusEl.innerHTML = '<span aria-hidden="true">✅ </span>' + (isEn ? ('Sent successfully to <strong>' + email + '</strong>!') : ('Envoyé avec succès vers <strong>' + email + '</strong> !'));
                            }
                            if (currentSendBtn) {
                                currentSendBtn.innerHTML = '<span aria-hidden="true">✅ </span>' + (isEn ? 'Sent!' : 'Envoyé !');
                                currentSendBtn.style.color = '#86efac';
                            }
                            setTimeout(function() {
                                var dialog = document.getElementById('device-picker-dialog');
                                if (dialog) dialog.close();
                            }, 1400);
                        })
                        .catch(function(err) {
                            if (btn) {
                                btn.disabled = false;
                                btn.innerHTML = '<span aria-hidden="true">📤 </span>' + (isEn ? 'Retry sending' : 'Réessayer l\'envoi');
                            }
                            if (statusEl) {
                                statusEl.style.background = 'rgba(239, 68, 68, 0.15)';
                                statusEl.style.color = '#fca5a5';
                                statusEl.innerHTML = '<span aria-hidden="true">❌ </span>' + (isEn ? 'Failed: ' : 'Échec : ') + err.message;
                            }
                        });
                    };

                    (function() {
                        var isEn = window.__CALIBRE_LANG__ === 'en';
                        var themeBtn = document.getElementById('global-theme-toggle');
                        if (!themeBtn) return;
                        var themes = ['dark', 'light', 'black'];
                        var themeLabels = isEn
                            ? { dark: 'Dark', light: 'Light', black: 'OLED' }
                            : { dark: 'Sombre', light: 'Clair', black: 'OLED' };
                        var themeIcons = { dark: '🌙', light: '☀️', black: '🌑' };
                        function updateBtn(t) {
                            var icon = document.getElementById('theme-toggle-icon');
                            var label = document.getElementById('theme-toggle-label');
                            if (icon) icon.textContent = themeIcons[t] || '🎨';
                            if (label) label.textContent = themeLabels[t] || (isEn ? 'Theme' : 'Thème');
                        }
                        var initial = localStorage.getItem('calibre-theme') || 'dark';
                        updateBtn(initial);

                        themeBtn.addEventListener('click', function() {
                            var cur = document.documentElement.getAttribute('data-theme') || 'dark';
                            var nextIdx = (themes.indexOf(cur) + 1) % themes.length;
                            var next = themes[nextIdx];
                            if (next === 'dark') {
                                document.documentElement.removeAttribute('data-theme');
                            } else {
                                document.documentElement.setAttribute('data-theme', next);
                            }
                            localStorage.setItem('calibre-theme', next);
                            updateBtn(next);
                        });
                    })();

                    (function() {
                        var isRegisterMode = false;
                        var usersExist = false;

                        window.openAuthModal = function() {
                            var dlg = document.getElementById('auth-modal-dialog');
                            if (dlg) dlg.showModal();
                        };

                        window.toggleAuthMode = function() {
                            isRegisterMode = !isRegisterMode;
                            updateAuthFormMode();
                        };

                        function updateAuthFormMode() {
                            var isEn = window.__CALIBRE_LANG__ === 'en';
                            var title = document.getElementById('auth-modal-title');
                            var submitLabel = document.getElementById('auth-submit-label');
                            var toggleBtn = document.getElementById('auth-toggle-mode-btn');
                            var indicator = document.getElementById('auth-mode-indicator');
                            var errBanner = document.getElementById('auth-error-banner');
                            if (errBanner) errBanner.style.display = 'none';

                            if (isRegisterMode) {
                                if (title) title.textContent = usersExist
                                    ? (isEn ? 'Create an account' : 'Créer un compte')
                                    : (isEn ? 'Initialize Admin' : 'Initialiser l\'administrateur');
                                if (submitLabel) submitLabel.textContent = usersExist
                                    ? (isEn ? 'Create account' : 'Créer le compte')
                                    : (isEn ? 'Create Admin' : 'Créer l\'administrateur');
                                if (toggleBtn) {
                                    var sp = toggleBtn.querySelector('span');
                                    if (sp) sp.textContent = isEn ? 'Sign in to existing account' : 'Se connecter à un compte existant';
                                }
                                if (indicator) indicator.textContent = usersExist
                                    ? (isEn ? 'Create a new reading profile for your library.' : 'Créez un nouveau profil de lecture pour votre bibliothèque.')
                                    : (isEn ? 'No users configured. Create the initial administrator account.' : 'Aucun utilisateur configuré. Créez le compte administrateur initial.');
                            } else {
                                if (title) title.textContent = isEn ? 'User Account' : 'Espace Utilisateur';
                                if (submitLabel) submitLabel.textContent = isEn ? 'Sign in' : 'Se connecter';
                                if (toggleBtn) {
                                    var sp = toggleBtn.querySelector('span');
                                    if (sp) sp.textContent = usersExist
                                        ? (isEn ? 'Create an account' : 'Créer un compte')
                                        : (isEn ? 'Initialize Admin' : 'Initialiser l\'administrateur');
                                }
                                if (indicator) indicator.textContent = isEn
                                    ? 'Sign in to manage your library and sync your e-readers.'
                                    : 'Connectez-vous pour gérer votre bibliothèque et synchroniser vos liseuses.';
                            }
                        }

                        window.checkAuthStatus = function() {
                            var isEn = window.__CALIBRE_LANG__ === 'en';
                            fetch('/api/auth/me')
                                .then(function(r) { return r.json(); })
                                .then(function(data) {
                                    usersExist = !!data.users_exist;
                                    var btnLabel = document.getElementById('auth-btn-label');
                                    var loggedOutView = document.getElementById('auth-logged-out-view');
                                    var loggedInView = document.getElementById('auth-logged-in-view');
                                    var displayUser = document.getElementById('auth-display-username');
                                    var displayRole = document.getElementById('auth-display-role');

                                    if (data.authenticated && data.user) {
                                        if (btnLabel) btnLabel.textContent = data.user.username;
                                        if (loggedOutView) loggedOutView.style.display = 'none';
                                        if (loggedInView) loggedInView.style.display = 'block';
                                        if (displayUser) displayUser.textContent = data.user.username;
                                        if (displayRole) displayRole.textContent = data.user.role === 'admin'
                                            ? (isEn ? 'Administrator' : 'Administrateur')
                                            : (isEn ? 'Member' : 'Membre');
                                    } else {
                                        if (btnLabel) btnLabel.textContent = usersExist
                                            ? (isEn ? 'Sign in' : 'Connexion')
                                            : (isEn ? 'Initialize' : 'Initialiser');
                                        if (loggedOutView) loggedOutView.style.display = 'block';
                                        if (loggedInView) loggedInView.style.display = 'none';
                                        if (!usersExist) {
                                            isRegisterMode = true;
                                        }
                                        updateAuthFormMode();
                                    }
                                })
                                .catch(function() {});
                        };

                        window.handleAuthSubmit = function() {
                            var usernameInp = document.getElementById('auth-username-input');
                            var passwordInp = document.getElementById('auth-password-input');
                            var errBanner = document.getElementById('auth-error-banner');
                            var submitBtn = document.getElementById('auth-submit-btn');

                            var username = usernameInp ? usernameInp.value.trim() : '';
                            var password = passwordInp ? passwordInp.value : '';

                            if (!username || !password) return;

                            var url = isRegisterMode ? '/api/auth/register' : '/api/auth/login';
                            var origText = submitBtn ? submitBtn.innerHTML : '';
                            if (submitBtn) {
                                submitBtn.disabled = true;
                                submitBtn.innerHTML = '<span>Chargement...</span>';
                            }
                            if (errBanner) errBanner.style.display = 'none';

                            fetch(url, {
                                method: 'POST',
                                headers: { 'Content-Type': 'application/json' },
                                body: JSON.stringify({ username: username, password: password })
                            })
                            .then(function(r) {
                                if (!r.ok) {
                                    return r.json().then(function(err) {
                                        throw new Error(err.error || 'Erreur lors de la requête');
                                    });
                                }
                                return r.json();
                            })
                            .then(function() {
                                if (isRegisterMode && !usersExist) {
                                    return fetch('/api/auth/login', {
                                        method: 'POST',
                                        headers: { 'Content-Type': 'application/json' },
                                        body: JSON.stringify({ username: username, password: password })
                                    }).then(function() {
                                        window.checkAuthStatus();
                                        var dlg = document.getElementById('auth-modal-dialog');
                                        if (dlg) dlg.close();
                                    });
                                } else {
                                    window.checkAuthStatus();
                                    var dlg = document.getElementById('auth-modal-dialog');
                                    if (dlg) dlg.close();
                                }
                            })
                            .catch(function(err) {
                                if (errBanner) {
                                    errBanner.textContent = err.message;
                                    errBanner.style.display = 'block';
                                }
                            })
                            .finally(function() {
                                if (submitBtn) {
                                    submitBtn.disabled = false;
                                    submitBtn.innerHTML = origText;
                                }
                            });
                        };

                        window.handleAuthLogout = function() {
                            fetch('/api/auth/logout', { method: 'POST' })
                                .then(function() {
                                    window.checkAuthStatus();
                                    var dlg = document.getElementById('auth-modal-dialog');
                                    if (dlg) dlg.close();
                                })
                                .catch(function() {});
                        };

                        window.checkAuthStatus();
                    })();
                    "#}
                </script>
            </body>
        </html>
    }
}
