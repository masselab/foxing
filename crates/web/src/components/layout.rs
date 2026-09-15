use crate::components::book_grid::BookGrid;
use crate::components::search_bar::SearchBar;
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

    let sort_url_recent = make_catalog_url(query.as_deref(), current_format.as_deref(), Some("recent"));
    let sort_url_title_asc = make_catalog_url(query.as_deref(), current_format.as_deref(), Some("title_asc"));
    let sort_url_title_desc = make_catalog_url(query.as_deref(), current_format.as_deref(), Some("title_desc"));
    let sort_url_author_asc = make_catalog_url(query.as_deref(), current_format.as_deref(), Some("author_asc"));

    view! {
        <html lang="fr">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1.0" />
                <title>"Bibliothèque d'Ebooks"</title>
                <style>
                    {r#"
                    :root {
                        --bg-primary: #0b0f19;
                        --bg-surface: #141c2e;
                        --bg-surface-elevated: #1e293b;
                        --bg-card: #131b2e;
                        --border-subtle: #222f46;
                        --border-default: #334155;
                        --border-focus: #38bdf8;
                        --text-primary: #f8fafc;
                        --text-secondary: #94a3b8;
                        --text-muted: #64748b;
                        --accent: #38bdf8;
                        --accent-hover: #0284c7;
                        --accent-subtle: rgba(56, 189, 248, 0.12);
                        --accent-border: rgba(56, 189, 248, 0.28);
                        --success: #10b981;
                        --radius-xs: 4px;
                        --radius-sm: 8px;
                        --radius-md: 12px;
                        --radius-lg: 20px;
                        --radius-xl: 24px;
                        --radius-full: 9999px;
                        --shadow-sm: 0 1px 3px 0 rgba(0, 0, 0, 0.3);
                        --shadow-md: 0 4px 12px -2px rgba(0, 0, 0, 0.4), 0 2px 6px -1px rgba(0, 0, 0, 0.3);
                        --shadow-lg: 0 12px 24px -4px rgba(0, 0, 0, 0.5), 0 4px 10px -2px rgba(0, 0, 0, 0.4);
                        --shadow-xl: 0 24px 38px -6px rgba(0, 0, 0, 0.6), 0 8px 16px -4px rgba(0, 0, 0, 0.4);
                        --elevation-1: var(--shadow-sm);
                        --elevation-2: var(--shadow-md);
                        --elevation-3: var(--shadow-xl);
                        --font: Inter, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
                    }
                    * { box-sizing: border-box; margin: 0; padding: 0; }
                    body {
                        background-color: var(--bg-primary);
                        color: var(--text-primary);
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
                        outline: 2px solid var(--accent);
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
                        border-bottom: 1px solid var(--border-subtle);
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
                        color: var(--text-primary);
                        letter-spacing: -0.025em;
                        display: flex;
                        align-items: center;
                        gap: 0.5rem;
                    }
                    .header-center {
                        flex: 1;
                        max-width: 480px;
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
                        border-radius: var(--radius-sm);
                        min-height: 44px;
                        padding: 0.625rem 1.25rem;
                        cursor: pointer;
                        text-decoration: none;
                        border: 1px solid transparent;
                        transition: all 0.15s cubic-bezier(0.4, 0, 0.2, 1);
                        white-space: nowrap;
                    }
                    .btn-primary {
                        background: var(--accent);
                        color: #0b0f19;
                        border-color: var(--accent);
                        box-shadow: var(--shadow-sm);
                    }
                    .btn-primary:hover {
                        background: var(--accent-hover);
                        border-color: var(--accent-hover);
                        color: #ffffff;
                        transform: translateY(-1px);
                        box-shadow: var(--shadow-md);
                    }
                    .btn-secondary {
                        background: var(--accent-subtle);
                        color: var(--accent);
                        border-color: var(--accent-border);
                    }
                    .btn-secondary:hover {
                        background: rgba(56, 189, 248, 0.2);
                        border-color: var(--accent);
                    }
                    .btn-ghost {
                        background: var(--bg-surface-elevated);
                        color: var(--text-primary);
                        border-color: var(--border-default);
                    }
                    .btn-ghost:hover {
                        border-color: var(--accent);
                        color: var(--accent);
                    }
                    .btn-sm {
                        min-height: 44px;
                        padding: 0.45rem 0.85rem;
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
                        background: rgba(11, 15, 25, 0.88);
                        backdrop-filter: blur(8px);
                        -webkit-backdrop-filter: blur(8px);
                        z-index: 9999;
                        display: flex;
                        align-items: center;
                        justify-content: center;
                        padding: 2rem;
                    }
                    .dropzone-modal {
                        background: var(--bg-surface);
                        border: 2px dashed var(--accent);
                        border-radius: var(--radius-xl);
                        padding: 3.5rem 2.5rem;
                        text-align: center;
                        display: flex;
                        flex-direction: column;
                        align-items: center;
                        gap: 1rem;
                        box-shadow: var(--shadow-xl);
                        max-width: 500px;
                        width: 100%;
                    }
                    .dropzone-icon {
                        font-size: 3.5rem;
                        line-height: 1;
                    }
                    .dropzone-title {
                        font-size: 1.4rem;
                        font-weight: 700;
                        color: var(--text-primary);
                        letter-spacing: -0.015em;
                    }
                    .dropzone-desc {
                        font-size: 0.95rem;
                        color: var(--text-secondary);
                        max-width: 45ch;
                    }
                    .dropzone-pill {
                        display: inline-block;
                        padding: 0.35rem 0.85rem;
                        background: var(--accent-subtle);
                        border: 1px solid var(--accent-border);
                        color: var(--accent);
                        font-size: 0.8rem;
                        font-weight: 600;
                        border-radius: var(--radius-full);
                    }
                    .search-island {
                        width: 100%;
                    }
                    .search-form {
                        display: flex;
                        align-items: center;
                        width: 100%;
                        background: var(--bg-surface);
                        border: 1px solid var(--border-default);
                        border-radius: var(--radius-full);
                        overflow: hidden;
                        box-shadow: var(--shadow-sm);
                        transition: border-color 0.2s, box-shadow 0.2s;
                        padding-left: 0.85rem;
                    }
                    .search-form:focus-within {
                        border-color: var(--accent);
                        box-shadow: 0 0 0 3px var(--accent-subtle);
                    }
                    .search-icon {
                        font-size: 0.95rem;
                        color: var(--text-muted);
                        margin-right: 0.25rem;
                    }
                    .search-input {
                        flex: 1;
                        background: transparent;
                        border: none;
                        padding: 0.65rem 0.75rem;
                        color: var(--text-primary);
                        font-size: 1rem;
                        font-family: inherit;
                        min-height: 44px;
                    }
                    .search-input:focus {
                        outline: none;
                    }
                    .btn-search {
                        background: transparent;
                        border: none;
                        padding: 0 0.85rem;
                        cursor: pointer;
                        font-size: 1rem;
                        color: var(--text-secondary);
                        min-height: 44px;
                        display: inline-flex;
                        align-items: center;
                        gap: 0.35rem;
                        transition: color 0.15s;
                    }
                    .btn-search:hover {
                        color: var(--accent);
                    }
                    .kbd-hint {
                        display: inline-flex;
                        align-items: center;
                        justify-content: center;
                        font-size: 0.7rem;
                        font-family: inherit;
                        font-weight: 700;
                        color: var(--text-muted);
                        background: var(--bg-surface-elevated);
                        border: 1px solid var(--border-default);
                        border-radius: var(--radius-xs);
                        padding: 0.1rem 0.35rem;
                        min-width: 18px;
                        height: 18px;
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
                        color: var(--text-muted);
                        font-weight: 600;
                    }
                    .filter-chips {
                        display: inline-flex;
                        background: var(--bg-surface);
                        padding: 4px;
                        border-radius: var(--radius-full);
                        border: 1px solid var(--border-subtle);
                        gap: 3px;
                    }
                    .chip {
                        display: inline-flex;
                        align-items: center;
                        justify-content: center;
                        padding: 0.35rem 0.95rem;
                        border-radius: var(--radius-full);
                        font-size: 0.825rem;
                        font-weight: 600;
                        text-decoration: none;
                        color: var(--text-secondary);
                        background: transparent;
                        border: 1px solid transparent;
                        transition: all 0.15s cubic-bezier(0.4, 0, 0.2, 1);
                        min-height: 36px;
                    }
                    .chip:hover {
                        color: var(--text-primary);
                    }
                    .chip.active {
                        color: #0b0f19;
                        background: var(--accent);
                        font-weight: 700;
                        box-shadow: var(--shadow-sm);
                    }
                    .sort-group {
                        display: flex;
                        align-items: center;
                        gap: 0.6rem;
                    }
                    .sort-select {
                        background: var(--bg-surface);
                        color: var(--text-primary);
                        border: 1px solid var(--border-default);
                        border-radius: var(--radius-sm);
                        padding: 0.45rem 1rem;
                        font-size: 0.85rem;
                        font-family: inherit;
                        font-weight: 500;
                        min-height: 44px;
                        cursor: pointer;
                        transition: border-color 0.2s, box-shadow 0.2s;
                    }
                    .sort-select:hover {
                        border-color: var(--accent);
                    }
                    .sort-select:focus {
                        border-color: var(--accent);
                        outline: none;
                        box-shadow: 0 0 0 2px var(--accent-subtle);
                    }
                    .book-grid {
                        display: grid;
                        grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
                        gap: 1.5rem;
                    }
                    .book-card {
                        background: var(--bg-card);
                        border: 1px solid var(--border-subtle);
                        border-radius: var(--radius-lg);
                        overflow: hidden;
                        display: flex;
                        flex-direction: column;
                        box-shadow: var(--shadow-sm);
                        transition: transform 0.2s cubic-bezier(0.4, 0, 0.2, 1), box-shadow 0.2s cubic-bezier(0.4, 0, 0.2, 1), border-color 0.2s;
                        padding: 0.75rem;
                        cursor: pointer;
                    }
                    .book-card:hover {
                        transform: translateY(-4px);
                        box-shadow: var(--shadow-lg);
                        border-color: rgba(56, 189, 248, 0.4);
                    }
                    .cover-wrapper {
                        width: 100%;
                        aspect-ratio: 2 / 3;
                        max-height: 280px;
                        background: #060911;
                        border-radius: var(--radius-sm);
                        display: flex;
                        align-items: center;
                        justify-content: center;
                        overflow: hidden;
                        margin-bottom: 0.75rem;
                        box-shadow: var(--shadow-sm);
                    }
                    .book-cover {
                        width: 100%;
                        height: 100%;
                        object-fit: cover;
                        transition: transform 0.3s cubic-bezier(0.4, 0, 0.2, 1);
                    }
                    .book-card:hover .book-cover {
                        transform: scale(1.03);
                    }
                    .placeholder-cover {
                        display: flex;
                        flex-direction: column;
                        align-items: center;
                        gap: 0.5rem;
                        color: var(--text-muted);
                    }
                    .placeholder-cover .icon { font-size: 3rem; }
                    .placeholder-cover .format-badge {
                        font-size: 0.7rem;
                        font-weight: 700;
                        background: var(--border-subtle);
                        color: var(--text-secondary);
                        padding: 0.2rem 0.5rem;
                        border-radius: var(--radius-xs);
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
                        padding: 0.18rem 0.5rem;
                        border-radius: var(--radius-full);
                        background: var(--accent-subtle);
                        color: var(--accent);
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
                        color: var(--text-primary);
                        display: -webkit-box;
                        -webkit-line-clamp: 2;
                        -webkit-box-orient: vertical;
                        overflow: hidden;
                        min-height: 2.7em;
                        transition: color 0.15s;
                    }
                    .book-title:hover {
                        color: var(--accent);
                    }
                    .book-author {
                        color: var(--text-secondary);
                        font-size: 0.825rem;
                        font-weight: 500;
                        margin-bottom: 0.5rem;
                        white-space: nowrap;
                        overflow: hidden;
                        text-overflow: ellipsis;
                    }
                    .book-desc-preview {
                        font-size: 0.8rem;
                        color: var(--text-muted);
                        line-height: 1.45;
                        margin-bottom: 0.75rem;
                        max-width: 65ch;
                        display: -webkit-box;
                        -webkit-line-clamp: 2;
                        -webkit-box-orient: vertical;
                        overflow: hidden;
                    }
                    .card-actions {
                        display: flex;
                        align-items: center;
                        gap: 0.5rem;
                        margin-top: auto;
                        padding-top: 0.5rem;
                        border-top: 1px solid var(--border-subtle);
                    }
                    .card-actions .btn-details {
                        flex: 1;
                    }
                    .download-actions {
                        display: flex;
                        gap: 0.35rem;
                        flex: 1;
                    }
                    .download-actions .btn {
                        flex: 1;
                        min-width: 0;
                    }
                    .book-modal-dialog {
                        border: none;
                        border-radius: var(--radius-xl);
                        background: transparent;
                        padding: 0;
                        max-width: 680px;
                        width: 92%;
                        margin: auto;
                        box-shadow: var(--shadow-xl);
                    }
                    .book-modal-dialog::backdrop {
                        background: rgba(11, 15, 25, 0.85);
                        backdrop-filter: blur(8px);
                    }
                    .modal-card {
                        background: var(--bg-surface);
                        border: 1px solid var(--border-default);
                        border-radius: var(--radius-xl);
                        overflow: hidden;
                        color: var(--text-primary);
                    }
                    .modal-header {
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        padding: 1.25rem 1.5rem;
                        border-bottom: 1px solid var(--border-subtle);
                    }
                    .modal-title {
                        font-size: 1.25rem;
                        font-weight: 700;
                        color: var(--text-primary);
                        margin: 0;
                        letter-spacing: -0.015em;
                    }
                    .btn-modal-close {
                        background: transparent;
                        border: none;
                        color: var(--text-muted);
                        font-size: 1rem;
                        cursor: pointer;
                        min-width: 44px;
                        min-height: 44px;
                        display: flex;
                        align-items: center;
                        gap: 0.4rem;
                        justify-content: center;
                        border-radius: var(--radius-sm);
                        padding: 0.4rem 0.6rem;
                        transition: color 0.15s, background-color 0.15s;
                    }
                    .btn-modal-close:hover {
                        color: var(--text-primary);
                        background-color: var(--bg-surface-elevated);
                    }
                    .modal-body {
                        display: flex;
                        flex-direction: row;
                        gap: 1.5rem;
                        padding: 1.5rem;
                    }
                    .modal-media {
                        width: 170px;
                        flex-shrink: 0;
                    }
                    .modal-cover {
                        width: 100%;
                        height: 235px;
                        object-fit: cover;
                        border-radius: var(--radius-sm);
                        box-shadow: var(--shadow-md);
                    }
                    .modal-placeholder-cover {
                        width: 100%;
                        height: 235px;
                        background: #060911;
                        border-radius: var(--radius-sm);
                        display: flex;
                        flex-direction: column;
                        align-items: center;
                        justify-content: center;
                        gap: 0.5rem;
                        color: var(--text-muted);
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
                        color: var(--text-muted);
                    }
                    .meta-value {
                        color: var(--text-primary);
                        font-weight: 600;
                    }
                    .modal-synopsis {
                        margin-top: 0.85rem;
                        padding: 0.85rem;
                        background: var(--bg-primary);
                        border: 1px solid var(--border-subtle);
                        border-radius: var(--radius-sm);
                        max-height: 180px;
                        overflow-y: auto;
                    }
                    .modal-synopsis h4 {
                        font-size: 0.75rem;
                        color: var(--accent);
                        margin-bottom: 0.4rem;
                        text-transform: uppercase;
                        letter-spacing: 0.05em;
                        font-weight: 700;
                    }
                    .synopsis-text {
                        font-size: 0.875rem;
                        line-height: 1.6;
                        color: var(--text-secondary);
                        white-space: pre-line;
                        max-width: 65ch;
                    }
                    .modal-synopsis-empty p {
                        font-size: 0.85rem;
                        color: var(--text-muted);
                        font-style: italic;
                    }
                    .modal-actions {
                        margin-top: 1.25rem;
                        display: flex;
                        gap: 0.75rem;
                        flex-wrap: wrap;
                    }
                    .empty-state {
                        text-align: center;
                        padding: 4rem 1.5rem;
                        background: var(--bg-surface);
                        border: 1px dashed var(--border-default);
                        border-radius: var(--radius-lg);
                        box-shadow: var(--shadow-sm);
                        display: flex;
                        flex-direction: column;
                        align-items: center;
                        gap: 0.75rem;
                        max-width: 540px;
                        margin: 2rem auto;
                    }
                    .empty-icon { font-size: 3.5rem; display: block; }
                    .empty-state h2 {
                        font-size: 1.25rem;
                        font-weight: 700;
                        color: var(--text-primary);
                    }
                    .empty-state p {
                        color: var(--text-secondary);
                        font-size: 0.95rem;
                        max-width: 50ch;
                    }
                    .empty-actions {
                        margin-top: 0.5rem;
                    }
                    @media (max-width: 640px) {
                        body {
                            padding: 0.75rem;
                        }
                        header {
                            flex-direction: column;
                            align-items: stretch;
                            gap: 1rem;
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
                            display: flex;
                            gap: 0.5rem;
                        }
                        .btn-upload-trigger {
                            flex: 2;
                        }
                        .btn-settings {
                            flex: 1;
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
                        .sort-group {
                            justify-content: space-between;
                        }
                        .sort-select {
                            flex: 1;
                        }
                        .book-grid {
                            grid-template-columns: repeat(2, minmax(0, 1fr));
                            gap: 0.75rem;
                        }
                        .cover-wrapper {
                            max-height: 220px;
                        }
                        .card-actions {
                            flex-direction: column;
                            align-items: stretch;
                        }
                        .download-actions {
                            width: 100%;
                        }
                        .download-actions .btn {
                            flex: 1;
                        }
                        .btn {
                            min-height: 44px;
                        }
                        .modal-body {
                            flex-direction: column;
                            align-items: center;
                        }
                        .modal-media {
                            width: 130px;
                        }
                        .modal-cover, .modal-placeholder-cover {
                            height: 180px;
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
                        color: var(--text-muted);
                        font-size: 0.85rem;
                        margin-top: auto;
                        padding-top: 2.5rem;
                        border-top: 1px solid var(--border-subtle);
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
                        <h3 class="dropzone-title">"Déposez vos ebooks ici"</h3>
                        <p class="dropzone-desc">"Formats EPUB ou PDF acceptés • Importation automatique"</p>
                        <span class="dropzone-pill">"Relâchez pour ajouter à votre bibliothèque"</span>
                    </div>
                </div>
                <div class="container">
                    <header>
                        <div class="brand-row">
                            <a href="/" class="brand-link" aria-label="Accueil Ebook Server">
                                <h1 class="brand">"📚 Ebook Server"</h1>
                            </a>
                        </div>
                        <div class="header-center">
                            <SearchBar initial_query=query.clone() />
                        </div>
                        <div class="header-actions">
                            <form action="/api/books/upload" method="post" enctype="multipart/form-data" class="hidden-form">
                                <input
                                    type="file"
                                    id="hidden-file-input"
                                    name="file"
                                    accept=".epub,.pdf"
                                    required
                                    aria-label="Sélectionner un fichier ebook (EPUB ou PDF)"
                                    onchange="if (this.files && this.files.length > 0) this.form.submit()"
                                />
                            </form>
                            <button
                                type="button"
                                class="btn btn-primary btn-upload-trigger"
                                onclick="document.getElementById('hidden-file-input').click()"
                                aria-label="Ajouter un livre (EPUB ou PDF)"
                                title="Formats acceptés : EPUB, PDF"
                            >
                                <span aria-hidden="true">"＋"</span>
                                <span>"Ajouter un livre"</span>
                            </button>
                            <a href="/settings/plugins" class="btn btn-ghost btn-settings" aria-label="Paramètres des plugins">
                                <span aria-hidden="true">"⚙️"</span>
                                <span>"Plugins"</span>
                            </a>
                        </div>
                    </header>
                    <main>
                        <div class="catalog-controls">
                            <div class="filter-group" role="group" aria-label="Filtrer par format">
                                <span class="filter-label">"Format :"</span>
                                <div class="filter-chips">
                                    <a href={url_all} class={class_all} aria-label="Tous les formats">"Tous"</a>
                                    <a href={url_epub} class={class_epub} aria-label="Format EPUB uniquement">"EPUB"</a>
                                    <a href={url_pdf} class={class_pdf} aria-label="Format PDF uniquement">"PDF"</a>
                                </div>
                            </div>
                            <div class="sort-group">
                                <label for="sort-select" class="sort-label">"Trier par :"</label>
                                <select
                                    id="sort-select"
                                    class="sort-select"
                                    aria-label="Trier le catalogue"
                                    onchange="window.location.href = this.value"
                                >
                                    <option value={sort_url_recent} selected={active_sort == "recent"}>"Récents"</option>
                                    <option value={sort_url_title_asc} selected={active_sort == "title_asc"}>"Titre (A-Z)"</option>
                                    <option value={sort_url_title_desc} selected={active_sort == "title_desc"}>"Titre (Z-A)"</option>
                                    <option value={sort_url_author_asc} selected={active_sort == "author_asc"}>"Auteur (A-Z)"</option>
                                </select>
                            </div>
                        </div>
                        <BookGrid books=books query=query format_filter=current_format />
                    </main>
                    <footer>
                        <p>"Serveur d'Ebooks léger & réactif • Axum + Leptos"</p>
                    </footer>
                </div>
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
                    "#}
                </script>
            </body>
        </html>
    }
}
