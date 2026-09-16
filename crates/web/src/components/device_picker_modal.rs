use crate::i18n::Language;
use leptos::prelude::*;

#[component]
pub fn DevicePickerModal(#[prop(default = Language::Fr)] lang: Language) -> impl IntoView {
    let title = if lang == Language::Fr {
        "📱 Envoyer vers une liseuse"
    } else {
        "📱 Send to E-reader"
    };
    let close_label = if lang == Language::Fr {
        "Fermer la boîte de dialogue"
    } else {
        "Close dialog"
    };
    let loading_label = if lang == Language::Fr {
        "Chargement des liseuses..."
    } else {
        "Loading e-readers..."
    };

    view! {
        <dialog id="device-picker-dialog" class="book-modal-dialog" onclick="if (event.target === this) this.close()">
            <div class="modal-card" style="max-width: 480px; margin: auto; border-radius: var(--md-sys-shape-corner-extra-large);">
                <div class="modal-header">
                    <div>
                        <h3 id="device-picker-title" class="modal-title">{title}</h3>
                        <span id="device-picker-book-title" style="display: block; font-size: 0.85rem; color: var(--md-sys-color-on-surface-variant); margin-top: 0.2rem;"></span>
                    </div>
                    <button
                        type="button"
                        class="btn-modal-close"
                        onclick="document.getElementById('device-picker-dialog').close()"
                        aria-label={close_label}
                    >
                        <span aria-hidden="true">"✕"</span>
                    </button>
                </div>
                <div class="modal-body" style="flex-direction: column; padding: 1.5rem; gap: 1.25rem;">
                    <div id="device-picker-loading" style="text-align: center; padding: 1.5rem; color: var(--md-sys-color-outline);">
                        <span style="font-size: 1.5rem; display: block; margin-bottom: 0.5rem;" aria-hidden="true">"⏳"</span>
                        <span>{loading_label}</span>
                    </div>
                    <div id="device-picker-content" style="display: none; flex-direction: column; gap: 1rem;"></div>
                    <div id="device-picker-status" style="display: none; padding: 0.75rem 1rem; border-radius: var(--radius-sm); font-size: 0.9rem; font-weight: 500;"></div>
                </div>
            </div>
        </dialog>
    }
}
