pub const THEME_BOOTSTRAP_SCRIPT: &str = r#"
                    (function() {
                        var t = localStorage.getItem('calibre-theme') || 'dark';
                        if (t !== 'dark') {
                            document.documentElement.setAttribute('data-theme', t);
                        }
                    })();
                    "#;

pub const CATALOG_PAGE_SCRIPT: &str = r#"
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

                            var params = new URLSearchParams();
                            var format = getParam('format');
                            var sort = getParam('sort');
                            if (query && query.trim()) params.set('q', query.trim());
                            if (format && format !== 'all') params.set('format', format);
                            if (sort) params.set('sort', sort);

                            catalogSection.classList.add('is-searching');
                            fetch('/fragments/books?' + params.toString(), {
                                signal: abortController.signal,
                                headers: { 'Accept': 'text/html' }
                            })
                                .then(function(res) {
                                    if (!res.ok) throw new Error('Search failed');
                                    return res.text();
                                })
                                .then(function(html) {
                                    var template = document.createElement('template');
                                    template.innerHTML = html.trim();
                                    var freshSection = template.content.getElementById('catalog-section');
                                    if (!freshSection) throw new Error('Unexpected catalog fragment');
                                    catalogSection.replaceWith(freshSection);
                                    catalogSection = freshSection;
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
                    "#;
