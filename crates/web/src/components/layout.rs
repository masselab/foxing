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
                        --bg-color: #0f172a;
                        --card-bg: #1e293b;
                        --text-primary: #f8fafc;
                        --text-secondary: #94a3b8;
                        --accent: #38bdf8;
                        --accent-hover: #0284c7;
                        --border: #334155;
                        --font: system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
                        --elevation-1: 0 4px 6px -1px rgba(0, 0, 0, 0.2), 0 2px 4px -2px rgba(0, 0, 0, 0.2);
                        --elevation-2: 0 10px 15px -3px rgba(0, 0, 0, 0.3), 0 4px 6px -4px rgba(0, 0, 0, 0.3);
                        --radius-sm: 6px;
                        --radius-md: 10px;
                        --radius-lg: 16px;
                    }
                    * { box-sizing: border-box; margin: 0; padding: 0; }
                    body {
                        background-color: var(--bg-color);
                        color: var(--text-primary);
                        font-family: var(--font);
                        line-height: 1.5;
                        padding: 1.5rem;
                    }
                    button:focus-visible,
                    input:focus-visible,
                    select:focus-visible,
                    a:focus-visible {
                        outline: 2px solid var(--accent);
                        outline-offset: 2px;
                    }
                    .container { max-width: 1200px; margin: 0 auto; }
                    header {
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        flex-wrap: wrap;
                        gap: 1rem;
                        padding-bottom: 1.5rem;
                        border-bottom: 1px solid var(--border);
                        margin-bottom: 2rem;
                    }
                    .brand { font-size: 1.5rem; font-weight: 700; color: var(--accent); }
                    .header-actions {
                        display: flex;
                        align-items: center;
                        gap: 0.75rem;
                        flex-wrap: wrap;
                    }
                    .btn-settings {
                        display: inline-flex;
                        align-items: center;
                        gap: 0.35rem;
                        background: var(--card-bg);
                        color: var(--text-primary);
                        text-decoration: none;
                        padding: 0.5rem 0.85rem;
                        border-radius: var(--radius-sm);
                        border: 1px solid var(--border);
                        font-size: 0.85rem;
                        min-height: 44px;
                        transition: border-color 0.2s;
                    }
                    .btn-settings:hover {
                        border-color: var(--accent);
                    }
                    .upload-box {
                        position: relative;
                        background: var(--card-bg);
                        border: 1px dashed var(--border);
                        border-radius: var(--radius-sm);
                        transition: border-color 0.2s, background-color 0.2s;
                    }
                    .upload-box.dragover {
                        border-color: var(--accent);
                        background-color: rgba(56, 189, 248, 0.1);
                    }
                    .upload-box form {
                        display: flex;
                        align-items: center;
                        flex-wrap: wrap;
                        gap: 0.5rem;
                        padding: 0.5rem 1rem;
                    }
                    .upload-box input[type="file"] {
                        color: var(--text-secondary);
                        font-size: 0.85rem;
                    }
                    .upload-box button {
                        background: var(--accent);
                        color: #0f172a;
                        font-weight: 600;
                        border: none;
                        padding: 0.4rem 0.8rem;
                        border-radius: var(--radius-sm);
                        cursor: pointer;
                        min-height: 44px;
                        transition: background 0.2s;
                    }
                    .upload-box button:hover { background: var(--accent-hover); }
                    .search-container { margin-bottom: 1.5rem; display: flex; justify-content: center; }
                    .search-form {
                        display: flex;
                        width: 100%;
                        max-width: 600px;
                        background: var(--card-bg);
                        border: 1px solid var(--border);
                        border-radius: var(--radius-sm);
                        overflow: hidden;
                    }
                    .search-input {
                        flex: 1;
                        background: transparent;
                        border: none;
                        padding: 0.75rem 1rem;
                        color: var(--text-primary);
                        font-size: 1rem;
                    }
                    .btn-search {
                        background: transparent;
                        border: none;
                        padding: 0.75rem 1rem;
                        cursor: pointer;
                        font-size: 1.1rem;
                    }
                    .catalog-controls {
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        flex-wrap: wrap;
                        gap: 1rem;
                        margin-bottom: 1.5rem;
                        padding: 0.75rem 1rem;
                        background: var(--card-bg);
                        border: 1px solid var(--border);
                        border-radius: var(--radius-md);
                        box-shadow: var(--elevation-1);
                    }
                    .filter-group {
                        display: flex;
                        align-items: center;
                        gap: 0.5rem;
                        flex-wrap: wrap;
                    }
                    .filter-label, .sort-label {
                        font-size: 0.85rem;
                        color: var(--text-secondary);
                        font-weight: 600;
                    }
                    .filter-chips {
                        display: flex;
                        gap: 0.35rem;
                    }
                    .chip {
                        display: inline-flex;
                        align-items: center;
                        justify-content: center;
                        padding: 0.35rem 0.75rem;
                        border-radius: 9999px;
                        font-size: 0.8rem;
                        font-weight: 600;
                        text-decoration: none;
                        color: var(--text-secondary);
                        background: var(--bg-color);
                        border: 1px solid var(--border);
                        transition: all 0.2s;
                        min-height: 36px;
                    }
                    .chip:hover {
                        color: var(--text-primary);
                        border-color: var(--accent);
                    }
                    .chip.active {
                        color: #0f172a;
                        background: var(--accent);
                        border-color: var(--accent);
                    }
                    .sort-group {
                        display: flex;
                        align-items: center;
                        gap: 0.5rem;
                    }
                    .sort-select {
                        background: var(--bg-color);
                        color: var(--text-primary);
                        border: 1px solid var(--border);
                        border-radius: var(--radius-sm);
                        padding: 0.4rem 0.75rem;
                        font-size: 0.85rem;
                        font-family: inherit;
                        min-height: 44px;
                        cursor: pointer;
                    }
                    .book-grid {
                        display: grid;
                        grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
                        gap: 1.5rem;
                    }
                    .book-card {
                        background: var(--card-bg);
                        border: 1px solid var(--border);
                        border-radius: var(--radius-md);
                        overflow: hidden;
                        display: flex;
                        flex-direction: column;
                        box-shadow: var(--elevation-1);
                        transition: transform 0.2s, box-shadow 0.2s;
                    }
                    .book-card:hover {
                        transform: translateY(-4px);
                        box-shadow: var(--elevation-2);
                    }
                    .cover-wrapper {
                        height: 260px;
                        background: #090d16;
                        display: flex;
                        align-items: center;
                        justify-content: center;
                        overflow: hidden;
                    }
                    .book-cover {
                        width: 100%;
                        height: 100%;
                        object-fit: cover;
                    }
                    .placeholder-cover {
                        display: flex;
                        flex-direction: column;
                        align-items: center;
                        gap: 0.5rem;
                        color: var(--text-secondary);
                    }
                    .placeholder-cover .icon { font-size: 3rem; }
                    .placeholder-cover .format-badge {
                        font-size: 0.7rem;
                        background: var(--border);
                        padding: 0.2rem 0.5rem;
                        border-radius: 4px;
                    }
                    .book-details {
                        padding: 1rem;
                        display: flex;
                        flex-direction: column;
                        flex: 1;
                    }
                    .card-format-tags {
                        display: flex;
                        gap: 0.35rem;
                        margin-bottom: 0.35rem;
                    }
                    .card-format-tag {
                        font-size: 0.65rem;
                        font-weight: 700;
                        padding: 0.15rem 0.45rem;
                        border-radius: 4px;
                        background: rgba(56, 189, 248, 0.15);
                        color: var(--accent);
                        border: 1px solid rgba(56, 189, 248, 0.25);
                    }
                    .book-title {
                        font-size: 1rem;
                        font-weight: 600;
                        margin-bottom: 0.25rem;
                        overflow: hidden;
                        text-overflow: ellipsis;
                        white-space: nowrap;
                    }
                    .book-author {
                        color: var(--text-secondary);
                        font-size: 0.85rem;
                        margin-bottom: 0.5rem;
                    }
                    .book-desc-preview {
                        font-size: 0.8rem;
                        color: var(--text-secondary);
                        line-height: 1.4;
                        margin-bottom: 0.75rem;
                        display: -webkit-box;
                        -webkit-line-clamp: 2;
                        -webkit-box-orient: vertical;
                        overflow: hidden;
                    }
                    .card-actions {
                        display: flex;
                        flex-direction: column;
                        gap: 0.5rem;
                        margin-top: auto;
                    }
                    .btn-details {
                        background: transparent;
                        color: var(--text-primary);
                        border: 1px solid var(--border);
                        padding: 0.35rem 0.65rem;
                        border-radius: var(--radius-sm);
                        font-size: 0.8rem;
                        font-weight: 600;
                        cursor: pointer;
                        min-height: 44px;
                        display: inline-flex;
                        align-items: center;
                        justify-content: center;
                        transition: all 0.2s;
                    }
                    .btn-details:hover {
                        border-color: var(--accent);
                        color: var(--accent);
                    }
                    .download-actions { display: flex; gap: 0.5rem; flex-wrap: wrap; }
                    .btn-download {
                        background: rgba(56, 189, 248, 0.15);
                        color: var(--accent);
                        border: 1px solid rgba(56, 189, 248, 0.3);
                        padding: 0.35rem 0.65rem;
                        border-radius: var(--radius-sm);
                        text-decoration: none;
                        font-size: 0.8rem;
                        font-weight: 600;
                        transition: background 0.2s;
                        min-height: 44px;
                        display: inline-flex;
                        align-items: center;
                        justify-content: center;
                        flex: 1;
                    }
                    .btn-download:hover { background: rgba(56, 189, 248, 0.3); }
                    .book-modal-dialog {
                        border: none;
                        border-radius: var(--radius-lg);
                        background: transparent;
                        padding: 0;
                        max-width: 680px;
                        width: 92%;
                        margin: auto;
                        box-shadow: 0 25px 50px -12px rgba(0, 0, 0, 0.7);
                    }
                    .book-modal-dialog::backdrop {
                        background: rgba(15, 23, 42, 0.8);
                        backdrop-filter: blur(4px);
                    }
                    .modal-card {
                        background: var(--card-bg);
                        border: 1px solid var(--border);
                        border-radius: var(--radius-lg);
                        overflow: hidden;
                        color: var(--text-primary);
                    }
                    .modal-header {
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        padding: 1rem 1.25rem;
                        border-bottom: 1px solid var(--border);
                    }
                    .modal-title {
                        font-size: 1.15rem;
                        font-weight: 700;
                        color: var(--text-primary);
                        margin: 0;
                    }
                    .btn-modal-close {
                        background: transparent;
                        border: none;
                        color: var(--text-secondary);
                        font-size: 1.25rem;
                        cursor: pointer;
                        min-width: 44px;
                        min-height: 44px;
                        display: flex;
                        align-items: center;
                        justify-content: center;
                        transition: color 0.2s;
                    }
                    .btn-modal-close:hover {
                        color: var(--text-primary);
                    }
                    .modal-body {
                        display: flex;
                        flex-direction: row;
                        gap: 1.25rem;
                        padding: 1.25rem;
                    }
                    .modal-media {
                        width: 160px;
                        flex-shrink: 0;
                    }
                    .modal-cover {
                        width: 100%;
                        height: 220px;
                        object-fit: cover;
                        border-radius: var(--radius-sm);
                        box-shadow: var(--elevation-2);
                    }
                    .modal-placeholder-cover {
                        width: 100%;
                        height: 220px;
                        background: #090d16;
                        border-radius: var(--radius-sm);
                        display: flex;
                        flex-direction: column;
                        align-items: center;
                        justify-content: center;
                        gap: 0.5rem;
                        color: var(--text-secondary);
                    }
                    .modal-placeholder-cover .icon { font-size: 3rem; }
                    .modal-info {
                        flex: 1;
                        display: flex;
                        flex-direction: column;
                    }
                    .modal-meta {
                        font-size: 0.9rem;
                        margin-bottom: 0.4rem;
                    }
                    .meta-label {
                        color: var(--text-secondary);
                    }
                    .meta-value {
                        color: var(--text-primary);
                        font-weight: 600;
                    }
                    .modal-synopsis {
                        margin-top: 0.75rem;
                        padding: 0.75rem;
                        background: var(--bg-color);
                        border: 1px solid var(--border);
                        border-radius: var(--radius-sm);
                        max-height: 180px;
                        overflow-y: auto;
                    }
                    .modal-synopsis h4 {
                        font-size: 0.8rem;
                        color: var(--accent);
                        margin-bottom: 0.35rem;
                        text-transform: uppercase;
                        letter-spacing: 0.05em;
                    }
                    .synopsis-text {
                        font-size: 0.85rem;
                        line-height: 1.5;
                        color: var(--text-secondary);
                        white-space: pre-line;
                    }
                    .modal-synopsis-empty p {
                        font-size: 0.85rem;
                        color: var(--text-secondary);
                        font-style: italic;
                    }
                    .modal-actions {
                        margin-top: 1rem;
                        display: flex;
                        gap: 0.5rem;
                        flex-wrap: wrap;
                    }
                    .btn-download-modal {
                        padding: 0.5rem 1rem;
                        font-size: 0.85rem;
                        flex: 0 1 auto;
                    }
                    .empty-state {
                        text-align: center;
                        padding: 4rem 1rem;
                        background: var(--card-bg);
                        border: 1px dashed var(--border);
                        border-radius: var(--radius-lg);
                        box-shadow: var(--elevation-1);
                    }
                    .empty-icon { font-size: 4rem; display: block; margin-bottom: 1rem; }
                    @media (max-width: 640px) {
                        body {
                            padding: 0.75rem;
                        }
                        header {
                            flex-direction: column;
                            align-items: stretch;
                            gap: 0.75rem;
                            margin-bottom: 1.25rem;
                            padding-bottom: 1rem;
                        }
                        .brand {
                            text-align: center;
                        }
                        .upload-box form {
                            width: 100%;
                            flex-direction: column;
                            align-items: stretch;
                        }
                        .upload-box input[type="file"] {
                            font-size: 1rem;
                            padding: 0.5rem 0;
                        }
                        .upload-box button {
                            min-height: 44px;
                            font-size: 1rem;
                        }
                        .search-container {
                            margin-bottom: 1.25rem;
                        }
                        .search-input {
                            font-size: 1rem;
                            padding: 0.75rem;
                        }
                        .btn-search {
                            min-width: 44px;
                            min-height: 44px;
                        }
                        .catalog-controls {
                            flex-direction: column;
                            align-items: stretch;
                            gap: 0.75rem;
                        }
                        .filter-group {
                            justify-content: space-between;
                        }
                        .sort-group {
                            justify-content: space-between;
                        }
                        .sort-select {
                            flex: 1;
                        }
                        .book-grid {
                            grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
                            gap: 0.75rem;
                        }
                        .cover-wrapper {
                            height: 190px;
                        }
                        .book-details {
                            padding: 0.75rem;
                        }
                        .btn-download {
                            min-height: 44px;
                            display: inline-flex;
                            align-items: center;
                            justify-content: center;
                            width: 100%;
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
                        color: var(--text-secondary);
                        font-size: 0.85rem;
                        margin-top: 3rem;
                        padding-top: 1.5rem;
                        border-top: 1px solid var(--border);
                    }
                    "#}
                </style>
            </head>
            <body>
                <div class="container">
                    <header>
                        <h1 class="brand">"📚 Ebook Server"</h1>
                        <div class="header-actions">
                            <a href="/settings/plugins" class="btn-settings" aria-label="Paramètres des plugins">
                                "⚙️ Plugins"
                            </a>
                            <div
                                class="upload-box"
                                id="upload-dropzone"
                                ondragover="event.preventDefault(); this.classList.add('dragover');"
                                ondragleave="this.classList.remove('dragover');"
                                ondrop="event.preventDefault(); this.classList.remove('dragover'); if (event.dataTransfer && event.dataTransfer.files.length > 0) { const inp = this.querySelector('input[type=file]'); inp.files = event.dataTransfer.files; inp.form.submit(); }"
                            >
                                <form action="/api/books/upload" method="post" enctype="multipart/form-data">
                                    <input
                                        type="file"
                                        name="file"
                                        accept=".epub,.pdf"
                                        required
                                        aria-label="Sélectionner un fichier ebook (EPUB ou PDF)"
                                        onchange="if (this.files && this.files.length > 0) this.form.submit()"
                                    />
                                    <button type="submit">"Ajouter"</button>
                                </form>
                            </div>
                        </div>
                    </header>
                    <main>
                        <div class="search-container">
                            <SearchBar initial_query=query.clone() />
                        </div>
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
            </body>
        </html>
    }
}
