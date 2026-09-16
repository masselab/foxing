use crate::i18n::Language;
use domain::BookSummary;
use leptos::prelude::*;

#[component]
pub fn OpdsPortalPage(
    books: Vec<BookSummary>,
    #[prop(default = Language::Fr)] lang: Language,
) -> impl IntoView {
    let book_items = books
        .into_iter()
        .map(|book| {
            let title = book.title.clone();
            let author = book.author_name.clone();
            let dl_buttons = book
                .file_ids
                .iter()
                .zip(book.formats.iter())
                .map(|(fid, fmt)| {
                    let dl_url = format!("/api/books/{fid}/download");
                    let label = fmt.to_string();
                    let aria = format!("Télécharger {} au format {}", title, label);
                    view! {
                        <a href={dl_url} class="btn btn-secondary btn-sm kindle-dl-btn" download aria-label={aria}>
                            <span aria-hidden="true">"📥 "</span>
                            {format!("Télécharger {label}")}
                        </a>
                    }
                })
                .collect::<Vec<_>>();

            view! {
                <div class="kindle-book-row">
                    <div class="kindle-book-info">
                        <span class="kindle-book-title">{title}</span>
                        <span class="kindle-book-author">{author}</span>
                    </div>
                    <div class="kindle-book-actions">
                        {dl_buttons}
                    </div>
                </div>
            }
        })
        .collect::<Vec<_>>();

    view! {
        <!DOCTYPE html>
        <html lang={lang.as_str()}>
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1.0" />
                <title>"Synchronisation Liseuse & OPDS — Ebook Server"</title>
                <style>
                    {r#"
                    :root {
                        --bg-primary: #0f172a;
                        --accent: #38bdf8;
                        --accent-hover: #0284c7;
                        --accent-border: rgba(56, 189, 248, 0.4);
                        --md-sys-color-surface: #0f172a;
                        --md-sys-color-surface-container: #1e293b;
                        --md-sys-color-surface-container-high: #243247;
                        --md-sys-color-surface-container-highest: #2d3d56;
                        --md-sys-color-on-surface: #f8fafc;
                        --md-sys-color-on-surface-variant: #94a3b8;
                        --md-sys-color-outline: #64748b;
                        --md-sys-color-outline-variant: #334155;
                        --md-sys-color-primary: #38bdf8;
                        --md-sys-color-on-primary: #0f172a;
                        --md-sys-shape-corner-medium: 12px;
                        --md-sys-shape-corner-large: 16px;
                        --md-sys-shape-corner-extra-large: 24px;
                        --elevation-1: 0 1px 3px rgba(0, 0, 0, 0.2);
                        --elevation-2: 0 4px 6px -1px rgba(0, 0, 0, 0.25);
                    }
                    [data-theme="light"] {
                        --bg-primary: #fdfbf7;
                        --md-sys-color-surface: #fdfbf7;
                        --md-sys-color-surface-container: #f4efe6;
                        --md-sys-color-surface-container-high: #eae3d6;
                        --md-sys-color-surface-container-highest: #ded5c4;
                        --md-sys-color-on-surface: #1e293b;
                        --md-sys-color-on-surface-variant: #475569;
                        --md-sys-color-outline: #94a3b8;
                        --md-sys-color-outline-variant: #cbd5e1;
                        --md-sys-color-primary: #0284c7;
                        --md-sys-color-on-primary: #ffffff;
                    }
                    [data-theme="black"] {
                        --bg-primary: #000000;
                        --md-sys-color-surface: #000000;
                        --md-sys-color-surface-container: #0d0d0d;
                        --md-sys-color-surface-container-high: #141414;
                        --md-sys-color-surface-container-highest: #1f1f1f;
                        --md-sys-color-outline-variant: #262626;
                    }
                    * {
                        box-sizing: border-box;
                        margin: 0;
                        padding: 0;
                    }
                    body {
                        font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
                        background: var(--md-sys-color-surface);
                        color: var(--md-sys-color-on-surface);
                        line-height: 1.5;
                        padding: 1rem;
                    }
                    .container {
                        max-width: 860px;
                        margin: 0 auto;
                        display: flex;
                        flex-direction: column;
                        gap: 1.5rem;
                    }
                    header {
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        padding: 0.75rem 0;
                        border-bottom: 1px solid var(--md-sys-color-outline-variant);
                    }
                    .brand {
                        font-size: 1.25rem;
                        font-weight: 700;
                        color: var(--md-sys-color-on-surface);
                        text-decoration: none;
                        display: flex;
                        align-items: center;
                        gap: 0.5rem;
                    }
                    .btn {
                        display: inline-flex;
                        align-items: center;
                        justify-content: center;
                        gap: 0.5rem;
                        font-family: inherit;
                        font-size: 0.875rem;
                        font-weight: 600;
                        border-radius: var(--md-sys-shape-corner-medium);
                        min-height: 44px;
                        padding: 0.625rem 1.25rem;
                        cursor: pointer;
                        text-decoration: none;
                        border: 1px solid transparent;
                        transition: all 0.2s cubic-bezier(0.2, 0, 0, 1);
                    }
                    .btn-primary {
                        background: var(--md-sys-color-primary);
                        color: var(--md-sys-color-on-primary);
                    }
                    .btn-secondary {
                        background: var(--md-sys-color-surface-container-highest);
                        color: var(--md-sys-color-on-surface);
                        border-color: var(--md-sys-color-outline-variant);
                    }
                    .btn-ghost {
                        background: transparent;
                        color: var(--md-sys-color-on-surface);
                        border-color: var(--md-sys-color-outline-variant);
                    }
                    .section-card {
                        background: var(--md-sys-color-surface-container);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        border-radius: var(--md-sys-shape-corner-large);
                        padding: 1.5rem;
                        box-shadow: var(--elevation-1);
                    }
                    .section-title {
                        font-size: 1.25rem;
                        font-weight: 700;
                        margin-bottom: 0.75rem;
                        display: flex;
                        align-items: center;
                        gap: 0.5rem;
                        color: var(--md-sys-color-on-surface);
                    }
                    .section-desc {
                        font-size: 0.95rem;
                        color: var(--md-sys-color-on-surface-variant);
                        margin-bottom: 1.25rem;
                    }
                    .steps-list {
                        list-style: none;
                        display: flex;
                        flex-direction: column;
                        gap: 0.85rem;
                        margin-bottom: 1.25rem;
                    }
                    .step-item {
                        display: flex;
                        gap: 0.75rem;
                        align-items: flex-start;
                        font-size: 0.95rem;
                    }
                    .step-num {
                        display: flex;
                        align-items: center;
                        justify-content: center;
                        width: 28px;
                        height: 28px;
                        border-radius: 50%;
                        background: var(--md-sys-color-primary);
                        color: var(--md-sys-color-on-primary);
                        font-weight: 700;
                        font-size: 0.85rem;
                        flex-shrink: 0;
                    }
                    .code-badge {
                        background: var(--md-sys-color-surface-container-high);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        padding: 0.2rem 0.5rem;
                        border-radius: 6px;
                        font-family: monospace;
                        font-size: 0.9rem;
                        color: var(--md-sys-color-primary);
                    }
                    .url-copy-row {
                        display: flex;
                        gap: 0.5rem;
                        align-items: center;
                        flex-wrap: wrap;
                        margin-top: 0.75rem;
                    }
                    .url-input {
                        flex: 1;
                        min-width: 260px;
                        min-height: 44px;
                        padding: 0.6rem 0.85rem;
                        border-radius: var(--md-sys-shape-corner-medium);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        background: var(--md-sys-color-surface-container-high);
                        color: var(--md-sys-color-on-surface);
                        font-family: monospace;
                        font-size: 1rem;
                    }
                    .kindle-book-row {
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        padding: 0.85rem 1rem;
                        border-bottom: 1px solid var(--md-sys-color-outline-variant);
                        gap: 1rem;
                        flex-wrap: wrap;
                    }
                    .kindle-book-row:last-child {
                        border-bottom: none;
                    }
                    .kindle-book-info {
                        display: flex;
                        flex-direction: column;
                        gap: 0.2rem;
                        min-width: 180px;
                        flex: 1;
                    }
                    .kindle-book-title {
                        font-weight: 700;
                        font-size: 1rem;
                        color: var(--md-sys-color-on-surface);
                    }
                    .kindle-book-author {
                        font-size: 0.85rem;
                        color: var(--md-sys-color-on-surface-variant);
                    }
                    .kindle-book-actions {
                        display: flex;
                        gap: 0.5rem;
                        flex-wrap: wrap;
                    }
                    .kindle-dl-btn {
                        min-height: 44px;
                    }
                    .copy-toast {
                        display: none;
                        color: #86efac;
                        font-size: 0.875rem;
                        font-weight: 600;
                        margin-left: 0.5rem;
                    }
                    @media (max-width: 600px) {
                        body {
                            padding: 0.5rem;
                        }
                        .kindle-book-row {
                            flex-direction: column;
                            align-items: stretch;
                        }
                        .kindle-book-actions {
                            width: 100%;
                        }
                        .kindle-dl-btn {
                            flex: 1;
                            width: 100%;
                        }
                    }
                    "#}
                </style>
            </head>
            <body>
                <div class="container">
                    <header>
                        <a href="/" class="brand">
                            <span aria-hidden="true">"📚"</span>
                            <span>"Ebook Server"</span>
                        </a>
                        <a href="/" class="btn btn-ghost" aria-label="Retour au catalogue complet">
                            <span aria-hidden="true">"← "</span>
                            <span>"Bibliothèque"</span>
                        </a>
                    </header>

                    <main style="display: flex; flex-direction: column; gap: 1.5rem;">
                        <section class="section-card" style="border-left: 4px solid var(--md-sys-color-primary);">
                            <h2 class="section-title">
                                <span aria-hidden="true">"📱"</span>
                                "Guide Amazon Kindle"
                            </h2>
                            <p class="section-desc">
                                "Pour transférer vos ebooks sur votre liseuse Kindle, vous disposez de deux méthodes simples et rapides :"
                            </p>
                            <div style="margin-bottom: 1.5rem;">
                                <h3 style="font-size: 1rem; font-weight: 700; margin-bottom: 0.5rem; color: var(--md-sys-color-primary);">
                                    "Méthode 1 : Téléchargement direct depuis le navigateur du Kindle (Recommandé)"
                                </h3>
                                <ul class="steps-list">
                                    <li class="step-item">
                                        <span class="step-num">"1"</span>
                                        <span>"Sur votre Kindle, ouvrez le menu (⋮) et appuyez sur "<strong style="color: var(--md-sys-color-on-surface);">"Navigateur Web"</strong>" (ou Navigateur expérimental)."</span>
                                    </li>
                                    <li class="step-item">
                                        <span class="step-num">"2"</span>
                                        <span>"Tapez l'adresse de cette page : "<code class="code-badge" id="kindle-addr-display">"http://.../opds"</code></span>
                                    </li>
                                    <li class="step-item">
                                        <span class="step-num">"3"</span>
                                        <span>"Appuyez sur le bouton "<strong style="color: var(--md-sys-color-primary);">"Télécharger"</strong>" en face de votre livre dans la liste ci-dessous. Le livre s'ajoute directement à votre bibliothèque Kindle !"</span>
                                    </li>
                                </ul>
                            </div>
                            <div>
                                <h3 style="font-size: 1rem; font-weight: 700; margin-bottom: 0.5rem; color: var(--md-sys-color-primary);">
                                    "Méthode 2 : Envoi sans fil par email (Send-to-Kindle)"
                                </h3>
                                <p class="section-desc" style="margin-bottom: 0;">
                                    "Sur la page d'accueil de la bibliothèque, cliquez sur la fiche du livre souhaité puis sur le bouton "<strong style="color: var(--md-sys-color-on-surface);">"📱 Liseuse"</strong>". Entrez votre adresse Kindle ("<code class="code-badge">"votre_nom@kindle.com"</code>") pour recevoir le livre sans fil !"
                                </p>
                            </div>
                        </section>

                        <section class="section-card">
                            <h2 class="section-title">
                                <span aria-hidden="true">"📡"</span>
                                "Flux OPDS pour Applications Mobiles"
                            </h2>
                            <p class="section-desc">
                                "Pour synchroniser vos liseuses Kobo ou vos applications (Moon+ Reader, FBReader, KOReader, Thorium), collez cette adresse dans l'onglet Catalogues OPDS :"
                            </p>
                            <div class="url-copy-row">
                                <input
                                    type="text"
                                    id="opds-feed-url-input"
                                    class="url-input"
                                    readonly=true
                                    value="/opds?format=xml"
                                    aria-label="URL du flux OPDS"
                                />
                                <button type="button" class="btn btn-primary" onclick="copyOpdsUrl(this)">
                                    <span aria-hidden="true">"📋 "</span>
                                    <span>"Copier l'URL OPDS"</span>
                                </button>
                                <a href="/opds?format=xml" class="btn btn-secondary" title="Afficher le flux XML brut">
                                    <span aria-hidden="true">"🔗 "</span>
                                    <span>"Flux XML brut"</span>
                                </a>
                            </div>
                            <span id="copy-toast" class="copy-toast">"✅ URL copiée dans le presse-papier !"</span>
                        </section>

                        <section class="section-card">
                            <h2 class="section-title">
                                <span aria-hidden="true">"📖"</span>
                                "Livres Disponibles (Téléchargement Direct)"
                            </h2>
                            <p class="section-desc">
                                "Téléchargez directement vos livres au format EPUB ou PDF :"
                            </p>
                            <div style="background: var(--md-sys-color-surface-container-high); border-radius: var(--md-sys-shape-corner-medium); overflow: hidden; border: 1px solid var(--md-sys-color-outline-variant);">
                                {book_items}
                            </div>
                        </section>
                    </main>
                </div>
                <script>
                    {r#"
                    (function() {
                        var curTheme = localStorage.getItem('calibre-theme') || 'dark';
                        if (curTheme !== 'dark') {
                            document.documentElement.setAttribute('data-theme', curTheme);
                        }
                        var fullUrl = window.location.origin + '/opds?format=xml';
                        var inp = document.getElementById('opds-feed-url-input');
                        if (inp) inp.value = fullUrl;
                        var kindleDisp = document.getElementById('kindle-addr-display');
                        if (kindleDisp) kindleDisp.textContent = window.location.origin + '/opds';
                    })();

                    function copyOpdsUrl(btn) {
                        var inp = document.getElementById('opds-feed-url-input');
                        if (!inp) return;
                        navigator.clipboard.writeText(inp.value).then(function() {
                            var toast = document.getElementById('copy-toast');
                            if (toast) {
                                toast.style.display = 'inline';
                                setTimeout(function() { toast.style.display = 'none'; }, 3000);
                            }
                        });
                    }
                    "#}
                </script>
            </body>
        </html>
    }
}
