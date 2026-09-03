use crate::components::book_grid::BookGrid;
use crate::components::search_bar::SearchBar;
use domain::BookSummary;
use leptos::prelude::*;

#[component]
pub fn AppLayout(
    books: Vec<BookSummary>,
    #[prop(default = None)] query: Option<String>,
) -> impl IntoView {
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
                    .upload-box form {
                        display: flex;
                        align-items: center;
                        flex-wrap: wrap;
                        gap: 0.5rem;
                        background: var(--card-bg);
                        padding: 0.5rem 1rem;
                        border-radius: var(--radius-sm);
                        border: 1px solid var(--border);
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
                        transition: background 0.2s;
                    }
                    .upload-box button:hover { background: var(--accent-hover); }
                    .search-container { margin-bottom: 2rem; display: flex; justify-content: center; }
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
                    .search-input:focus-visible {
                        outline: 2px solid var(--accent);
                        outline-offset: 2px;
                    }
                    .btn-search {
                        background: transparent;
                        border: none;
                        padding: 0.75rem 1rem;
                        cursor: pointer;
                        font-size: 1.1rem;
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
                        margin-bottom: 1rem;
                        flex: 1;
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
                    }
                    .btn-download:hover { background: rgba(56, 189, 248, 0.3); }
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
                            <div class="upload-box">
                                <form action="/api/books/upload" method="post" enctype="multipart/form-data">
                                    <input
                                        type="file"
                                        name="file"
                                        accept=".epub,.pdf"
                                        required
                                        aria-label="Sélectionner un fichier ebook (EPUB ou PDF)"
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
                        <BookGrid books=books query=query />
                    </main>
                    <footer>
                        <p>"Serveur d'Ebooks léger & réactif • Axum + Leptos"</p>
                    </footer>
                </div>
            </body>
        </html>
    }
}
