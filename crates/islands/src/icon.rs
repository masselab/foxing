use leptos::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconName {
    Brand,
    Library,
    Ereader,
    Settings,
    Account,
    ThemeDark,
    ThemeLight,
    ThemeBlack,
    Search,
    Add,
    Close,
    Check,
    Warning,
    Info,
    Download,
    Upload,
    Mail,
    Device,
    Package,
    Trash,
    Edit,
    Send,
    Read,
    External,
    Contents,
    Bookmark,
    BookmarkFilled,
}

impl IconName {
    fn paths(self) -> &'static str {
        match self {
            Self::Brand => "<path d=\"M12 9.2 7.8 7.4 4.2 2.8 3 12.7l9 5.3 9-5.3-1.2-9.9-3.6 4.6z\"/><path d=\"M12 9.2V18\"/><path d=\"M3 16.3 12 21.5l9-5.2\"/><circle cx=\"7.8\" cy=\"11.8\" r=\"1\" fill=\"currentColor\" stroke=\"none\"/><circle cx=\"16.2\" cy=\"11.8\" r=\"1\" fill=\"currentColor\" stroke=\"none\"/>",
            Self::Library => "<path d=\"M4 4h4v16H4z\"/><path d=\"M10 4h4v16h-4z\"/><path d=\"m16.5 5 3.5 1-3.5 14-3-1\"/>",
            Self::Ereader => "<rect x=\"5\" y=\"3\" width=\"14\" height=\"18\" rx=\"2\"/><path d=\"M9 7h6M9 10.5h6M9 14h4\"/>",
            Self::Settings => "<circle cx=\"12\" cy=\"12\" r=\"3\"/><path d=\"M12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5.3 5.3l2.1 2.1M16.6 16.6l2.1 2.1M5.3 18.7l2.1-2.1M16.6 7.4l2.1-2.1\"/>",
            Self::Account => "<circle cx=\"12\" cy=\"8\" r=\"4\"/><path d=\"M4 21c1.5-4 4.5-6 8-6s6.5 2 8 6\"/>",
            Self::ThemeDark => "<path d=\"M20 14.5A8 8 0 0 1 9.5 4 8 8 0 1 0 20 14.5z\"/>",
            Self::ThemeLight => "<circle cx=\"12\" cy=\"12\" r=\"4\"/><path d=\"M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4\"/>",
            Self::ThemeBlack => "<circle cx=\"12\" cy=\"12\" r=\"9\"/><path d=\"M12 3a9 9 0 0 0 0 18z\" fill=\"currentColor\"/>",
            Self::Search => "<circle cx=\"11\" cy=\"11\" r=\"7\"/><path d=\"m20 20-3.5-3.5\"/>",
            Self::Add => "<path d=\"M12 5v14M5 12h14\"/>",
            Self::Close => "<path d=\"M6 6l12 12M18 6 6 18\"/>",
            Self::Check => "<path d=\"m5 12.5 4.5 4.5L19 7.5\"/>",
            Self::Warning => "<path d=\"M12 3.5 2.5 20h19z\"/><path d=\"M12 10v4.5\"/><circle cx=\"12\" cy=\"17\" r=\"0.6\" fill=\"currentColor\"/>",
            Self::Info => "<circle cx=\"12\" cy=\"12\" r=\"9\"/><path d=\"M12 11v6\"/><circle cx=\"12\" cy=\"7.8\" r=\"0.6\" fill=\"currentColor\"/>",
            Self::Download => "<path d=\"M12 4v11M7 10.5l5 5 5-5M5 20h14\"/>",
            Self::Upload => "<path d=\"M12 16V5M7 9.5l5-5 5 5M5 20h14\"/>",
            Self::Mail => "<rect x=\"3\" y=\"5\" width=\"18\" height=\"14\" rx=\"2\"/><path d=\"m3.5 6.5 8.5 7 8.5-7\"/>",
            Self::Device => "<rect x=\"6\" y=\"2.5\" width=\"12\" height=\"19\" rx=\"2\"/><path d=\"M10.5 18.5h3\"/>",
            Self::Package => "<path d=\"M3.5 7.5 12 3l8.5 4.5v9L12 21l-8.5-4.5z\"/><path d=\"M3.5 7.5 12 12l8.5-4.5M12 12v9\"/>",
            Self::Trash => "<path d=\"M4 7h16M9 7V4h6v3M6.5 7l1 13h9l1-13\"/>",
            Self::Edit => "<path d=\"M4 20h4L19 9l-4-4L4 16z\"/><path d=\"m13.5 6.5 4 4\"/>",
            Self::Send => "<path d=\"M21 3 10 14\"/><path d=\"M21 3 14 21l-4-7-7-4z\"/>",
            Self::Read => "<path d=\"M3 5.5c3-1 6-1 9 1 3-2 6-2 9-1V19c-3-1-6-1-9 1-3-2-6-2-9-1z\"/><path d=\"M12 6.5V20\"/>",
            Self::External => "<path d=\"M14 4h6v6M20 4l-9 9\"/><path d=\"M18 14v6H4V6h6\"/>",
            Self::Contents => "<path d=\"M9 6h11M9 12h11M12 18h8\"/><circle cx=\"4.5\" cy=\"6\" r=\"0.6\" fill=\"currentColor\"/><circle cx=\"4.5\" cy=\"12\" r=\"0.6\" fill=\"currentColor\"/><circle cx=\"7.5\" cy=\"18\" r=\"0.6\" fill=\"currentColor\"/>",
            Self::Bookmark => "<path d=\"M6.5 3.5h11v17L12 16.5l-5.5 4z\"/>",
            Self::BookmarkFilled => "<path d=\"M6.5 3.5h11v17L12 16.5l-5.5 4z\" fill=\"currentColor\"/>",
        }
    }
}

#[component]
pub fn Icon(name: IconName) -> impl IntoView {
    view! {
        <svg
            class="icon"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="1.6"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
            focusable="false"
            inner_html=name.paths()
        ></svg>
    }
}
