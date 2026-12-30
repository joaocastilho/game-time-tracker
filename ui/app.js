const invoke =
    window.__TAURI__?.core?.invoke ??
    (async () => {
        throw new Error('Tauri API not available (running outside Tauri)');
    });

// ==========================================================================
// Application State
// ==========================================================================

let runningProcesses = [];
let view = { name: 'games', gameId: null, orphaned: false, tab: 'overview' };
let lastGames = [];
let lastSessionsMap = {};
let lastState = { active_sessions: {} };
let lastOrphaned = {};
let lastSettings = {
    notifications_enabled: true,
    notification_duration_secs: 5,
    notification_position: 'bottom-right',
};
let lastDataFingerprint = '';

let searchQuery = '';
let gameSort = localStorage.getItem('gtt-game-sort') || 'playtime';
let sessionSort = localStorage.getItem('gtt-session-sort') || 'newest';
let sessionRange = 'all'; // 'all' | '7d' | '30d'
let selectedSessionDayKey = null; // null | 'YYYY-MM-DD'
let archivedSectionOpen = localStorage.getItem('gtt-archived-open') !== 'false';

// Modal state
let gameDialogMode = 'add'; // 'add' | 'edit'
let editingGameId = null;
let sessionDialogMode = 'add'; // 'add' | 'edit'
let editingSessionIndex = null;
let confirmResolver = null;
let comboboxActiveIdx = -1;
let comboboxCandidates = [];
let pendingToasts = [];

// ==========================================================================
// DOM References
// ==========================================================================

const el = {
    srAnnouncer: document.getElementById('sr-announcer'),
    appFavicon: document.getElementById('app-favicon'),
    brandHomeBtn: document.getElementById('brand-home-btn'),
    brandIconSvg: document.getElementById('brand-icon-svg'),
    headerLiveStatus: document.getElementById('header-live-status'),
    headerLiveText: document.getElementById('header-live-text'),
    openDataBtn: document.getElementById('open-data-btn'),
    settingsBtn: document.getElementById('settings-btn'),
    themeToggleBtn: document.getElementById('theme-toggle-btn'),
    themeIconSvg: document.getElementById('theme-icon-svg'),
    refreshBtn: document.getElementById('refresh-btn'),
    headerPrimaryBtn: document.getElementById('header-primary-btn'),
    headerPrimaryLabel: document.getElementById('header-primary-label'),

    gamesView: document.getElementById('games-view'),
    overviewStrip: document.getElementById('overview-strip'),
    overviewTotalTime: document.getElementById('overview-total-time'),
    overviewTodayTime: document.getElementById('overview-today-time'),
    overviewGamesCount: document.getElementById('overview-games-count'),
    overviewSessionsCount: document.getElementById('overview-sessions-count'),
    overviewAvgSession: document.getElementById('overview-avg-session'),
    overview14dLabel: document.getElementById('overview-14d-label'),
    overview14dTotal: document.getElementById('overview-14d-total'),
    activitySparkbar: document.getElementById('activity-sparkbar'),
    libraryToolbar: document.getElementById('library-toolbar'),
    gameSearchInput: document.getElementById('game-search-input'),
    searchShortcutHint: document.getElementById('search-shortcut-hint'),
    searchClearBtn: document.getElementById('search-clear-btn'),
    gameSortGroup: document.getElementById('game-sort-group'),
    gameList: document.getElementById('game-list'),

    sessionsView: document.getElementById('sessions-view'),
    backBtn: document.getElementById('back-btn'),
    detailSectionTabs: document.getElementById('detail-section-tabs'),
    tabOverviewBtn: document.getElementById('tab-overview-btn'),
    tabSessionsBtn: document.getElementById('tab-sessions-btn'),
    detailSessionsTabCount: document.getElementById('detail-sessions-tab-count'),
    gameOverviewSection: document.getElementById('game-overview-section'),
    gameSessionsSection: document.getElementById('game-sessions-section'),
    openAllSessionsBtn: document.getElementById('open-all-sessions-btn'),
    openAllSessionsLabel: document.getElementById('open-all-sessions-label'),
    overviewRecentList: document.getElementById('overview-recent-list'),
    sessionsGameStrip: document.getElementById('sessions-game-strip'),
    sessionsContextTitle: document.getElementById('sessions-context-title'),
    sessionsContextLive: document.getElementById('sessions-context-live'),
    sessionsContextElapsed: document.getElementById('sessions-context-elapsed'),
    sessionsContextArchived: document.getElementById('sessions-context-archived'),
    sessionsContextTotal: document.getElementById('sessions-context-total'),
    detailArchiveGameBtn: document.getElementById('detail-archive-game-btn'),
    detailArchiveIconSvg: document.getElementById('detail-archive-icon-svg'),
    detailArchiveLabel: document.getElementById('detail-archive-label'),
    detailEditGameBtn: document.getElementById('detail-edit-game-btn'),
    deleteOrphanedPageBtn: document.getElementById('delete-orphaned-page-btn'),
    detailHero: document.querySelector('#sessions-view .detail-hero'),
    sessionsTitle: document.getElementById('sessions-title'),
    detailLiveIndicator: document.getElementById('detail-live-indicator'),
    detailArchivedIndicator: document.getElementById('detail-archived-indicator'),
    detailExecRow: document.getElementById('detail-exec-row'),
    detailExecText: document.getElementById('detail-exec-text'),
    copyExecBtn: document.getElementById('copy-exec-btn'),
    sessionsTelemetry: document.getElementById('sessions-telemetry'),
    detail14dLabel: document.getElementById('detail-14d-label'),
    detail14dTotal: document.getElementById('detail-14d-total'),
    detailActivitySparkbar: document.getElementById('detail-activity-sparkbar'),
    activeSessionBanner: document.getElementById('active-session-banner'),
    activeSessionStarted: document.getElementById('active-session-started'),
    activeSessionElapsed: document.getElementById('active-session-elapsed'),
    sessionRangeGroup: document.getElementById('session-range-group'),
    sessionSortGroup: document.getElementById('session-sort-group'),
    sessionsFilteredSummary: document.getElementById('sessions-filtered-summary'),
    clearDayFilterBtn: document.getElementById('clear-day-filter-btn'),
    dayFilterPillLabel: document.getElementById('day-filter-pill-label'),
    sessionsList: document.getElementById('sessions-list'),
    statusbarAlertsBtn: document.getElementById('statusbar-alerts-btn'),
    statusbarAlertsText: document.getElementById('statusbar-alerts-text'),

    gameDialog: document.getElementById('game-dialog'),
    gameDialogTitle: document.getElementById('game-dialog-title'),
    closeGameDialogBtn: document.getElementById('close-game-dialog-btn'),
    cancelGameDialogBtn: document.getElementById('cancel-game-dialog-btn'),
    submitGameDialogBtn: document.getElementById('submit-game-dialog-btn'),
    gameDialogForm: document.getElementById('game-dialog-form'),
    gameNameInput: document.getElementById('game-name-input'),
    gameExecInput: document.getElementById('game-exec-input'),
    execDropdownBtn: document.getElementById('exec-dropdown-btn'),
    refreshExeBtn: document.getElementById('refresh-exe-btn'),
    execAutocompleteList: document.getElementById('exec-autocomplete-list'),
    runningQuickPick: document.getElementById('running-quick-pick'),
    runningQuickList: document.getElementById('running-quick-list'),
    gameFormError: document.getElementById('game-form-error'),

    sessionDialog: document.getElementById('session-dialog'),
    sessionDialogTitle: document.getElementById('session-dialog-title'),
    closeSessionDialogBtn: document.getElementById('close-session-dialog-btn'),
    cancelSessionDialogBtn: document.getElementById('cancel-session-dialog-btn'),
    submitSessionDialogBtn: document.getElementById('submit-session-dialog-btn'),
    sessionDialogForm: document.getElementById('session-dialog-form'),
    sessionDurationHelper: document.getElementById('session-duration-helper'),
    sessionHoursInput: document.getElementById('session-hours-input'),
    sessionMinsInput: document.getElementById('session-mins-input'),
    sessionStartInput: document.getElementById('session-start-input'),
    sessionEndInput: document.getElementById('session-end-input'),
    sessionPreviewBar: document.getElementById('session-preview-bar'),
    sessionPreviewText: document.getElementById('session-preview-text'),
    sessionFormError: document.getElementById('session-form-error'),

    confirmDialog: document.getElementById('confirm-dialog'),
    confirmDialogTitle: document.getElementById('confirm-dialog-title'),
    confirmDialogMessage: document.getElementById('confirm-dialog-message'),
    closeConfirmDialogBtn: document.getElementById('close-confirm-dialog-btn'),
    cancelConfirmBtn: document.getElementById('cancel-confirm-btn'),
    acceptConfirmBtn: document.getElementById('accept-confirm-btn'),

    settingsDialog: document.getElementById('settings-dialog'),
    settingsDialogForm: document.getElementById('settings-dialog-form'),
    closeSettingsDialogBtn: document.getElementById('close-settings-dialog-btn'),
    cancelSettingsDialogBtn: document.getElementById('cancel-settings-dialog-btn'),
    submitSettingsDialogBtn: document.getElementById('submit-settings-dialog-btn'),
    previewNotificationBtn: document.getElementById('preview-notification-btn'),
    settingsNotifyToggle: document.getElementById('settings-notify-toggle'),
    settingsDurationSection: document.getElementById('settings-duration-section'),
    settingsDurationInput: document.getElementById('settings-duration-input'),
    notifyPosGrid: document.getElementById('notify-pos-grid'),
    notifyPosValue: document.getElementById('notify-pos-value'),
    inlinePreviewSecs: document.getElementById('inline-preview-secs'),
    inlinePreviewGame: document.getElementById('inline-preview-game'),
    inlinePreviewMeta: document.getElementById('inline-preview-meta'),
    settingsFormError: document.getElementById('settings-form-error'),

    toastRegion: document.getElementById('toast-region'),
};

// ==========================================================================
// Theme Management
// ==========================================================================

function applyTheme(theme) {
    const resolved = theme === 'light' ? 'light' : 'dark';
    document.documentElement.dataset.theme = resolved;
    localStorage.setItem('gtt-theme', resolved);
    const useEl = el.themeIconSvg.querySelector('use');
    if (useEl) {
        useEl.setAttribute('href', resolved === 'dark' ? '#ic-sun' : '#ic-moon');
    }
    el.themeToggleBtn.title =
        resolved === 'dark' ? 'Switch to light theme' : 'Switch to dark theme';
}

applyTheme(localStorage.getItem('gtt-theme') || 'dark');

el.themeToggleBtn.addEventListener('click', () => {
    const current = document.documentElement.dataset.theme;
    applyTheme(current === 'dark' ? 'light' : 'dark');
});

// ==========================================================================
// Window Size Persistence (Tauri + Fallback)
// ==========================================================================

(async () => {
    try {
        const saved = localStorage.getItem('gtt-window-size');
        if (saved && window.__TAURI__?.window) {
            const { width, height } = JSON.parse(saved);
            if (width >= 520 && height >= 440) {
                const win = window.__TAURI__.window.getCurrentWindow();
                const LogicalSize =
                    window.__TAURI__.window.LogicalSize || window.__TAURI__.dpi?.LogicalSize;
                try {
                    if (LogicalSize) {
                        await win.setSize(new LogicalSize(width, height));
                    } else {
                        await win.setSize({ width, height });
                    }
                } catch {
                    try {
                        await win.setSize({ width, height });
                    } catch {
                        // Ignore resize failures on unsupported environments
                    }
                }
            }
        }
    } catch {
        // Ignore storage read errors
    }

    try {
        if (window.__TAURI__?.window) {
            const win = window.__TAURI__.window.getCurrentWindow();
            let resizeTimer;
            win.onResized(({ payload }) => {
                clearTimeout(resizeTimer);
                resizeTimer = setTimeout(async () => {
                    try {
                        const factor = await win.scaleFactor();
                        const logicalWidth = Math.round(payload.width / factor);
                        const logicalHeight = Math.round(payload.height / factor);
                        if (logicalWidth >= 520 && logicalHeight >= 440) {
                            localStorage.setItem(
                                'gtt-window-size',
                                JSON.stringify({ width: logicalWidth, height: logicalHeight })
                            );
                        }
                    } catch {
                        // Ignore
                    }
                }, 400);
            });
        }
    } catch {
        // Ignore
    }
})();

// ==========================================================================
// Top-Layer Animation & Light-Dismiss Helpers (Modern Web Guidance)
// ==========================================================================

let supportsDisplayTransition;
function canTransitionDisplay() {
    if (supportsDisplayTransition !== undefined) return supportsDisplayTransition;
    if (!window.CSS?.supports?.('transition-behavior', 'allow-discrete') || !document.body) {
        return false;
    }
    const probe = document.createElement('div');
    probe.style.cssText = 'transition: display 1s allow-discrete !important; display: block;';
    document.body.appendChild(probe);
    getComputedStyle(probe).display;
    probe.style.display = 'none';
    supportsDisplayTransition = getComputedStyle(probe).display === 'block';
    probe.remove();
    return supportsDisplayTransition;
}

function supportsTopLayerExit() {
    return Boolean(window.CSS?.supports?.('overlay', 'auto') && canTransitionDisplay());
}

async function closeTopLayer(element, isPopover = false) {
    if (!element) return;
    if (!supportsTopLayerExit()) {
        element.setAttribute('data-closing', '');
        const animations = element.getAnimations({ subtree: true });
        if (animations.length > 0) {
            await Promise.race([
                Promise.allSettled(animations.map((a) => a.finished)),
                new Promise((r) => setTimeout(r, 400)),
            ]);
        }
        if (!element.hasAttribute('data-closing')) return;
        element.removeAttribute('data-closing');
    }

    if (isPopover) {
        try {
            if (typeof element.hidePopover === 'function') {
                element.hidePopover();
            } else {
                element.classList.remove(':popover-open');
            }
        } catch {
            // Already closed
        }
    } else if (element.open) {
        element.close();
    }
}

function setupDialogBehavior(dialog, onClosed) {
    // Fallback light-dismiss for runtimes without <dialog closedby="any">
    if (!('closedBy' in HTMLDialogElement.prototype)) {
        dialog.addEventListener('click', (event) => {
            if (event.target !== dialog) return;
            const rect = dialog.getBoundingClientRect();
            const inside =
                rect.top <= event.clientY &&
                event.clientY <= rect.top + rect.height &&
                rect.left <= event.clientX &&
                event.clientX <= rect.left + rect.width;
            if (!inside) {
                closeTopLayer(dialog);
            }
        });
    }

    dialog.addEventListener('cancel', (event) => {
        if (!supportsTopLayerExit()) {
            event.preventDefault();
            closeTopLayer(dialog);
        }
    });

    dialog.addEventListener('close', () => {
        if (typeof onClosed === 'function') onClosed();
        flushPendingToasts();
    });
}

function isAnyModalOpen() {
    return (
        el.gameDialog.open ||
        el.sessionDialog.open ||
        el.confirmDialog.open ||
        el.settingsDialog.open
    );
}

// ==========================================================================
// Toast Notifications (popover="manual" + ariaNotify / live region fallback)
// ==========================================================================

const activeToasts = [];
let toastIdCounter = 0;

function announceForScreenReader(text) {
    if (typeof document.ariaNotify === 'function') {
        try {
            document.ariaNotify(text);
            return;
        } catch {
            // Fall through to ARIA live region
        }
    }
    el.srAnnouncer.textContent = '';
    requestAnimationFrame(() => {
        el.srAnnouncer.textContent = text;
    });
}

function repositionToasts() {
    let offsetBottom = 42;
    for (let i = activeToasts.length - 1; i >= 0; i--) {
        const entry = activeToasts[i];
        entry.node.style.bottom = `${offsetBottom}px`;
        const h = entry.node.offsetHeight || 44;
        offsetBottom += h + 10;
    }
}

function removeToastEntry(entry, restoreFocus) {
    const idx = activeToasts.indexOf(entry);
    if (idx === -1) return;
    clearTimeout(entry.timer);
    activeToasts.splice(idx, 1);

    const hadFocus = entry.node.contains(document.activeElement);
    closeTopLayer(entry.node, true).finally(() => {
        entry.node.remove();
        repositionToasts();
        if (restoreFocus && hadFocus) {
            if (activeToasts.length > 0) {
                const nextBtn = activeToasts[activeToasts.length - 1].node.querySelector('.toast-close');
                nextBtn?.focus();
            } else if (entry.triggerEl && entry.triggerEl.isConnected) {
                entry.triggerEl.focus();
            }
        }
    });
}

function showToast(message, { variant = 'info', durationMs = 3600 } = {}) {
    if (isAnyModalOpen()) {
        pendingToasts.push({ message, variant, durationMs });
        return;
    }

    const triggerEl = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const id = `toast-${++toastIdCounter}`;
    const node = document.createElement('div');
    node.id = id;
    node.className = `toast-item${variant === 'error' ? ' is-error' : ''}`;
    node.setAttribute('popover', 'manual');

    const textSpan = document.createElement('span');
    textSpan.className = 'toast-text';
    textSpan.textContent = message;

    const closeBtn = document.createElement('button');
    closeBtn.type = 'button';
    closeBtn.className = 'toast-close';
    closeBtn.setAttribute('popovertarget', id);
    closeBtn.setAttribute('popovertargetaction', 'hide');
    closeBtn.setAttribute('aria-label', 'Dismiss notification');
    closeBtn.innerHTML = '<svg width="14" height="14" aria-hidden="true"><use href="#ic-close"/></svg>';

    node.append(textSpan, closeBtn);
    el.toastRegion.appendChild(node);

    const entry = { node, timer: null, triggerEl, paused: false };
    activeToasts.push(entry);

    const scheduleDismiss = () => {
        clearTimeout(entry.timer);
        if (entry.paused) return;
        entry.timer = setTimeout(() => {
            if (node.contains(document.activeElement)) {
                entry.paused = true;
                return;
            }
            removeToastEntry(entry, false);
        }, durationMs);
    };

    node.addEventListener('mouseenter', () => {
        entry.paused = true;
        clearTimeout(entry.timer);
    });
    node.addEventListener('mouseleave', () => {
        if (!node.contains(document.activeElement)) {
            entry.paused = false;
            scheduleDismiss();
        }
    });
    node.addEventListener('focusin', () => {
        entry.paused = true;
        clearTimeout(entry.timer);
    });
    node.addEventListener('focusout', () => {
        setTimeout(() => {
            if (!node.contains(document.activeElement)) {
                entry.paused = false;
                scheduleDismiss();
            }
        }, 0);
    });

    closeBtn.addEventListener('click', (e) => {
        e.preventDefault();
        removeToastEntry(entry, true);
    });

    try {
        if (typeof node.showPopover === 'function') {
            node.showPopover();
        } else {
            node.classList.add(':popover-open');
        }
    } catch {
        node.classList.add(':popover-open');
    }

    requestAnimationFrame(repositionToasts);
    announceForScreenReader(message);
    scheduleDismiss();
}

function flushPendingToasts() {
    if (isAnyModalOpen() || pendingToasts.length === 0) return;
    const queue = pendingToasts.splice(0, pendingToasts.length);
    for (const item of queue) {
        showToast(item.message, { variant: item.variant, durationMs: item.durationMs });
    }
}

// ==========================================================================
// Formatting & Visual Identity Utilities
// ==========================================================================

function escapeHtml(value) {
    if (value === null || value === undefined) return '';
    const str = String(value);
    if (str === '') return '';
    return str
        .replace(/&/g, '&amp;')
        .replace(/</g, '&lt;')
        .replace(/>/g, '&gt;')
        .replace(/"/g, '&quot;')
        .replace(/'/g, '&#039;');
}

function formatDuration(totalSecs) {
    const safe = Math.max(0, Math.floor(totalSecs || 0));
    const hours = Math.floor(safe / 3600);
    const minutes = Math.floor((safe % 3600) / 60);
    const seconds = safe % 60;
    return `${hours}h ${minutes}m ${seconds}s`;
}

function formatDurationCompact(totalSecs) {
    const safe = Math.max(0, Math.floor(totalSecs || 0));
    const hours = Math.floor(safe / 3600);
    const minutes = Math.floor((safe % 3600) / 60);
    const seconds = safe % 60;
    if (hours > 0) return `${hours}h ${minutes}m`;
    if (minutes > 0) return `${minutes}m ${seconds}s`;
    return `${seconds}s`;
}

function formatShortHours(totalSecs) {
    const safe = Math.max(0, Math.floor(totalSecs || 0));
    const hours = Math.floor(safe / 3600);
    const minutes = Math.floor((safe % 3600) / 60);
    if (hours > 0) return `${hours}h ${minutes}m`;
    return `${minutes}m`;
}

function toLocalDatetimeValue(isoString) {
    if (!isoString) return '';
    const d = new Date(isoString);
    if (isNaN(d.getTime())) return '';
    const pad = (n) => String(n).padStart(2, '0');
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(
        d.getHours()
    )}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

function fromLocalDatetimeValue(localVal) {
    if (!localVal) return null;
    const d = new Date(localVal);
    if (isNaN(d.getTime())) return null;
    return d.toISOString();
}

function localDateKey(dateObj) {
    const pad = (n) => String(n).padStart(2, '0');
    return `${dateObj.getFullYear()}-${pad(dateObj.getMonth() + 1)}-${pad(dateObj.getDate())}`;
}

function formatDayHeading(dateObj) {
    const now = new Date();
    const todayKey = localDateKey(now);
    const yesterday = new Date(now);
    yesterday.setDate(now.getDate() - 1);
    const yesterdayKey = localDateKey(yesterday);
    const key = localDateKey(dateObj);

    if (key === todayKey) return 'Today';
    if (key === yesterdayKey) return 'Yesterday';

    const opts = { month: 'short', day: 'numeric' };
    if (dateObj.getFullYear() !== now.getFullYear()) {
        opts.year = 'numeric';
    }
    return dateObj.toLocaleDateString(undefined, opts);
}

function formatRelativeLastPlayed(dateObj) {
    if (!dateObj || isNaN(dateObj.getTime())) return 'Never played';
    const now = new Date();
    const diffMs = now.getTime() - dateObj.getTime();
    const diffMins = Math.floor(diffMs / 60000);
    const todayKey = localDateKey(now);
    const targetKey = localDateKey(dateObj);

    if (diffMins < 2) return 'Just now';
    if (targetKey === todayKey) {
        return `Today, ${dateObj.toLocaleTimeString(undefined, {
            hour: 'numeric',
            minute: '2-digit',
        })}`;
    }

    const yesterday = new Date(now);
    yesterday.setDate(now.getDate() - 1);
    if (targetKey === localDateKey(yesterday)) return 'Yesterday';

    const diffDays = Math.floor(diffMs / 86400000);
    if (diffDays > 1 && diffDays < 7) return `${diffDays} days ago`;

    const opts = { month: 'short', day: 'numeric' };
    if (dateObj.getFullYear() !== now.getFullYear()) opts.year = 'numeric';
    return dateObj.toLocaleDateString(undefined, opts);
}

function formatSessionRangeParts(startIso, endIso) {
    const start = new Date(startIso);
    const timeOpts = { hour: 'numeric', minute: '2-digit' };
    const startTime = start.toLocaleTimeString(undefined, timeOpts);

    if (!endIso) {
        return { startLabel: startTime, endLabel: 'Ongoing', crossesMidnight: false };
    }

    const end = new Date(endIso);
    const endTime = end.toLocaleTimeString(undefined, timeOpts);

    if (localDateKey(start) === localDateKey(end)) {
        return { startLabel: startTime, endLabel: endTime, crossesMidnight: false };
    }

    const endDate = end.toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
    return {
        startLabel: startTime,
        endLabel: `${endDate}, ${endTime}`,
        crossesMidnight: true,
    };
}

function getTimeOfDayLabel(dateObj) {
    const h = dateObj.getHours();
    if (h >= 5 && h < 12) return 'Morning';
    if (h >= 12 && h < 17) return 'Afternoon';
    if (h >= 17 && h < 22) return 'Evening';
    return 'Late night';
}

function buildDayTimelineHtml(startIso, endIso, isLongest) {
    const start = new Date(startIso);
    if (isNaN(start.getTime())) return '';
    const startMins = start.getHours() * 60 + start.getMinutes() + start.getSeconds() / 60;
    const startPct = Math.max(0, Math.min(99, (startMins / 1440) * 100));

    let segsHtml = '';
    const cls = isLongest ? 'day-timeline-seg is-longest' : 'day-timeline-seg';

    if (!endIso) {
        segsHtml = `<span class="${cls}" style="left:${startPct.toFixed(2)}%;width:4%"></span>`;
    } else {
        const end = new Date(endIso);
        const durMins = Math.max(1, (end.getTime() - start.getTime()) / 60000);
        if (localDateKey(start) === localDateKey(end)) {
            const widthPct = Math.min(100 - startPct, Math.max(3.5, (durMins / 1440) * 100));
            segsHtml = `<span class="${cls}" style="left:${startPct.toFixed(2)}%;width:${widthPct.toFixed(2)}%"></span>`;
        } else {
            // Spans midnight: show primary segment to midnight + softer continuation from 00:00
            const firstW = Math.max(3.5, 100 - startPct);
            const endMins = end.getHours() * 60 + end.getMinutes() + end.getSeconds() / 60;
            const wrapW = Math.min(100, Math.max(3.5, (endMins / 1440) * 100));
            segsHtml =
                `<span class="${cls}" style="left:${startPct.toFixed(2)}%;width:${firstW.toFixed(2)}%"></span>` +
                `<span class="${cls} is-wrap" style="left:0%;width:${wrapW.toFixed(2)}%"></span>`;
        }
    }

    return `
        <div class="session-timeline-col" aria-hidden="true">
            <div class="day-timeline">
                <span class="day-timeline-tick t-6"></span>
                <span class="day-timeline-tick t-12"></span>
                <span class="day-timeline-tick t-18"></span>
                ${segsHtml}
            </div>
            <div class="day-timeline-axis tabular-nums">
                <span>0h</span><span>12h</span><span>24h</span>
            </div>
        </div>
    `;
}

function suggestNameFromExe(exe) {
    const base = String(exe || '')
        .trim()
        .replace(/\.exe$/i, '');
    if (!base) return '';
    return base
        .replace(/[_-]+/g, ' ')
        .replace(/([a-z])([A-Z])/g, '$1 $2')
        .replace(/([A-Za-z])(\d)/g, '$1 $2')
        .replace(/(\d)([A-Z][a-z])/g, '$1 $2')
        .replace(/\s+/g, ' ')
        .trim()
        .replace(/\b\w/g, (c) => c.toUpperCase());
}

// ==========================================================================
// Domain Computations
// ==========================================================================

function getGameMetrics(game, nowSecs) {
    const sessions = lastSessionsMap[game.id] || [];
    let recordedSecs = 0;
    let longestSecs = 0;
    let lastPlayedMs = 0;

    for (const s of sessions) {
        const dur = Math.max(0, Number(s.duration_secs) || 0);
        recordedSecs += dur;
        if (dur > longestSecs) longestSecs = dur;
        const ts = new Date(s.end || s.start).getTime();
        if (!isNaN(ts) && ts > lastPlayedMs) lastPlayedMs = ts;
    }

    const activeSession = game.archived
        ? null
        : (lastState.active_sessions || {})[game.id] || null;
    let liveElapsedSecs = 0;
    if (activeSession) {
        const startSecs = new Date(activeSession.start).getTime() / 1000;
        liveElapsedSecs = Math.floor(Math.max(0, nowSecs - startSecs));
        lastPlayedMs = nowSecs * 1000;
    }

    const totalSecs = recordedSecs + liveElapsedSecs;
    const avgSecs = sessions.length > 0 ? Math.round(recordedSecs / sessions.length) : liveElapsedSecs;

    return {
        sessions,
        sessionCount: sessions.length,
        recordedSecs,
        liveElapsedSecs,
        totalSecs,
        avgSecs,
        longestSecs: Math.max(longestSecs, liveElapsedSecs),
        lastPlayedMs,
        isRunning: Boolean(activeSession),
        activeSession,
    };
}

function computeLast14DaysActivity(nowSecs, filterGameId = null) {
    const today = new Date(nowSecs * 1000);
    today.setHours(0, 0, 0, 0);

    const days = [];
    const byKey = new Map();
    for (let i = 13; i >= 0; i--) {
        const d = new Date(today);
        d.setDate(today.getDate() - i);
        const key = localDateKey(d);
        const entry = {
            key,
            date: d,
            secs: 0,
            isToday: i === 0,
            hasLive: false,
        };
        days.push(entry);
        byKey.set(key, entry);
    }

    const addSessions = (map) => {
        for (const [id, list] of Object.entries(map || {})) {
            if (filterGameId && id !== filterGameId) continue;
            for (const s of list || []) {
                const start = new Date(s.start);
                if (isNaN(start.getTime())) continue;
                const bucket = byKey.get(localDateKey(start));
                if (bucket) {
                    bucket.secs += Math.max(0, Number(s.duration_secs) || 0);
                }
            }
        }
    };

    // `lastSessionsMap` already contains both tracked and orphaned game sessions
    addSessions(lastSessionsMap);

    for (const [id, active] of Object.entries(lastState.active_sessions || {})) {
        if (filterGameId && id !== filterGameId) continue;
        const start = new Date(active.start);
        if (isNaN(start.getTime())) continue;
        const elapsed = Math.floor(Math.max(0, nowSecs - start.getTime() / 1000));
        const bucket = byKey.get(localDateKey(start)) || days[days.length - 1];
        if (bucket) {
            bucket.secs += elapsed;
            bucket.hasLive = true;
        }
    }

    return days;
}

function renderInteractiveSparkbar(
    containerEl,
    labelEl,
    totalEl,
    days,
    { selectedKey = null, onDayClick = null } = {}
) {
    const total14dSecs = days.reduce((acc, d) => acc + d.secs, 0);
    const maxDaySecs = Math.max(1, ...days.map((d) => d.secs));
    const defaultLabel = 'Last 14 days';
    const defaultTotal = formatShortHours(total14dSecs);

    labelEl.textContent = defaultLabel;
    totalEl.textContent = defaultTotal;

    containerEl.innerHTML = days
        .map((day, idx) => {
            const pct = day.secs > 0 ? Math.max(12, Math.round((day.secs / maxDaySecs) * 100)) : 8;
            const dateLabel = day.isToday
                ? 'Today'
                : day.date.toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
            const valLabel = day.secs > 0 ? formatDurationCompact(day.secs) : 'No sessions';
            const colClasses = [
                'spark-col',
                onDayClick && day.secs > 0 ? 'is-clickable' : '',
                selectedKey && selectedKey === day.key ? 'is-selected' : '',
            ]
                .filter(Boolean)
                .join(' ');
            const barClasses = [
                'spark-bar',
                day.secs > 0 ? 'has-time' : '',
                day.isToday ? 'is-today' : '',
                day.hasLive ? 'is-live' : '',
            ]
                .filter(Boolean)
                .join(' ');
            const titleAttr =
                onDayClick && day.secs > 0
                    ? ` title="Click to filter ${escapeHtml(dateLabel)}"`
                    : '';
            return `<div class="${colClasses}" data-idx="${idx}" data-key="${escapeHtml(day.key)}" data-has-time="${day.secs > 0 ? '1' : '0'}" data-label="${escapeHtml(dateLabel)}" data-val="${escapeHtml(valLabel)}"${titleAttr}><div class="${barClasses}" style="height:${pct}%"></div></div>`;
        })
        .join('');

    containerEl.onmouseover = (e) => {
        const col = e.target.closest?.('.spark-col');
        if (!col) return;
        labelEl.textContent = col.getAttribute('data-label') || defaultLabel;
        totalEl.textContent = col.getAttribute('data-val') || defaultTotal;
    };
    containerEl.onmouseleave = () => {
        labelEl.textContent = defaultLabel;
        totalEl.textContent = defaultTotal;
    };
    containerEl.onclick = onDayClick
        ? (e) => {
              const col = e.target.closest?.('.spark-col');
              if (!col || col.getAttribute('data-has-time') !== '1') return;
              const key = col.getAttribute('data-key');
              if (key) onDayClick(key, col.getAttribute('data-label') || key);
          }
        : null;
}

function computeFingerprint() {
    const activeEntries = Object.entries(lastState.active_sessions || {})
        .sort((a, b) => a[0].localeCompare(b[0]))
        .map(([id, s]) => `${id}:${s.start}`);

    return JSON.stringify({
        view,
        searchQuery,
        gameSort,
        sessionSort,
        sessionRange,
        selectedSessionDayKey,
        games: lastGames,
        sessions: lastSessionsMap,
        orphaned: lastOrphaned,
        active: activeEntries,
    });
}

// ==========================================================================
// Rendering — Header, Overview, Games Library, Sessions Detail
// ==========================================================================

const FAVICON_IDLE_URI =
    "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64'%3E%3Cdefs%3E%3ClinearGradient id='p' x1='0' y1='25' x2='0' y2='58' gradientUnits='userSpaceOnUse'%3E%3Cstop offset='0%25' stop-color='%23F8FAFC'/%3E%3Cstop offset='100%25' stop-color='%23CBD5E1'/%3E%3C/linearGradient%3E%3ClinearGradient id='a' x1='0' y1='6' x2='0' y2='14' gradientUnits='userSpaceOnUse'%3E%3Cstop offset='0%25' stop-color='%23FBBF24'/%3E%3Cstop offset='100%25' stop-color='%23F59E0B'/%3E%3C/linearGradient%3E%3C/defs%3E%3Cpath d='M24 12A18.8 18.8 0 0 1 40 12' fill='none' stroke='%2311151D' stroke-width='9.2' stroke-linecap='round'/%3E%3Cpath d='M24 12A18.8 18.8 0 0 1 40 12' fill='none' stroke='url(%23a)' stroke-width='6.2' stroke-linecap='round'/%3E%3Cpath d='M16.5 24.9H47.5C53.5 24.9 56.8 29 58.2 35L60.8 48.2C62 53.8 57.6 58.6 52 57.8C48.3 57.2 45.6 54.4 43.6 50.8C41 46.2 36.8 44.4 32 44.4C27.2 44.4 23 46.2 20.4 50.8C18.4 54.4 15.7 57.2 12 57.8C6.4 58.6 2 53.8 3.2 48.2L5.8 35C7.2 29 10.5 24.9 16.5 24.9Z' fill='url(%23p)' stroke='%2311151D' stroke-width='2.4' stroke-linejoin='round'/%3E%3Cpath d='M18.6 31.4V41M13.8 36.2H23.4' stroke='%2311151D' stroke-width='4.5' stroke-linecap='round'/%3E%3Ccircle cx='46.8' cy='32.6' r='4' fill='%23F59E0B'/%3E%3Ccircle cx='40' cy='39.2' r='3.6' fill='%2311151D'/%3E%3C/svg%3E";

const FAVICON_LIVE_URI =
    "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64'%3E%3Cdefs%3E%3ClinearGradient id='p' x1='0' y1='25' x2='0' y2='58' gradientUnits='userSpaceOnUse'%3E%3Cstop offset='0%25' stop-color='%23F8FAFC'/%3E%3Cstop offset='100%25' stop-color='%23CBD5E1'/%3E%3C/linearGradient%3E%3ClinearGradient id='a' x1='0' y1='6' x2='0' y2='14' gradientUnits='userSpaceOnUse'%3E%3Cstop offset='0%25' stop-color='%234ADE80'/%3E%3Cstop offset='100%25' stop-color='%2322C55E'/%3E%3C/linearGradient%3E%3C/defs%3E%3Cpath d='M24 12A18.8 18.8 0 0 1 40 12' fill='none' stroke='%2311151D' stroke-width='9.2' stroke-linecap='round'/%3E%3Cpath d='M24 12A18.8 18.8 0 0 1 40 12' fill='none' stroke='url(%23a)' stroke-width='6.2' stroke-linecap='round'/%3E%3Cpath d='M16.5 24.9H47.5C53.5 24.9 56.8 29 58.2 35L60.8 48.2C62 53.8 57.6 58.6 52 57.8C48.3 57.2 45.6 54.4 43.6 50.8C41 46.2 36.8 44.4 32 44.4C27.2 44.4 23 46.2 20.4 50.8C18.4 54.4 15.7 57.2 12 57.8C6.4 58.6 2 53.8 3.2 48.2L5.8 35C7.2 29 10.5 24.9 16.5 24.9Z' fill='url(%23p)' stroke='%2311151D' stroke-width='2.4' stroke-linejoin='round'/%3E%3Cpath d='M18.6 31.4V41M13.8 36.2H23.4' stroke='%2311151D' stroke-width='4.5' stroke-linecap='round'/%3E%3Ccircle cx='46.8' cy='32.6' r='4' fill='%2322C55E'/%3E%3Ccircle cx='40' cy='39.2' r='3.6' fill='%2311151D'/%3E%3Ccircle cx='55.2' cy='11.2' r='5.4' fill='%2322C55E' stroke='%2311151D' stroke-width='1.9'/%3E%3C/svg%3E";

function renderHeaderState() {
    const activeIds = Object.keys(lastState.active_sessions || {});
    const isLive = activeIds.length > 0;
    if (isLive) {
        el.headerLiveStatus.classList.remove('hidden');
        el.headerLiveText.textContent =
            activeIds.length === 1 ? 'Tracking 1 game' : `Tracking ${activeIds.length} games`;
    } else {
        el.headerLiveStatus.classList.add('hidden');
    }

    const brandUse = el.brandIconSvg?.querySelector('use');
    const nextBrandRef = isLive ? '#ic-brand-live' : '#ic-brand';
    if (brandUse && brandUse.getAttribute('href') !== nextBrandRef) {
        brandUse.setAttribute('href', nextBrandRef);
    }
    if (el.appFavicon) {
        const nextFav = isLive ? FAVICON_LIVE_URI : FAVICON_IDLE_URI;
        if (el.appFavicon.getAttribute('href') !== nextFav) {
            el.appFavicon.setAttribute('href', nextFav);
        }
    }

    if (view.name === 'sessions' && !view.orphaned) {
        el.headerPrimaryBtn.classList.remove('hidden');
        el.headerPrimaryLabel.textContent = 'Log session';
    } else if (view.name === 'sessions' && view.orphaned) {
        el.headerPrimaryBtn.classList.add('hidden');
    } else {
        el.headerPrimaryBtn.classList.remove('hidden');
        el.headerPrimaryLabel.textContent = 'Add game';
    }
}

function renderOverview(nowSecs) {
    const orphanedEntries = Object.entries(lastOrphaned || {});
    const hasAnyData = lastGames.length > 0 || orphanedEntries.length > 0;
    if (!hasAnyData) {
        el.overviewStrip.classList.add('hidden');
        el.libraryToolbar.classList.add('hidden');
        return;
    }

    el.overviewStrip.classList.remove('hidden');
    el.libraryToolbar.classList.remove('hidden');

    let grandTotalSecs = 0;
    let totalRecordedSecs = 0;
    let totalSessions = 0;

    for (const game of lastGames) {
        const m = getGameMetrics(game, nowSecs);
        grandTotalSecs += m.totalSecs;
        totalRecordedSecs += m.recordedSecs;
        totalSessions += m.sessionCount;
    }
    for (const [, list] of orphanedEntries) {
        for (const s of list || []) {
            const dur = Math.max(0, Number(s.duration_secs) || 0);
            grandTotalSecs += dur;
            totalRecordedSecs += dur;
            totalSessions += 1;
        }
    }

    const avgSessionSecs = totalSessions > 0 ? Math.round(totalRecordedSecs / totalSessions) : 0;
    const days = computeLast14DaysActivity(nowSecs);
    const todaySecs = days[days.length - 1]?.secs || 0;
    const hasLive = Object.keys(lastState.active_sessions || {}).length > 0;

    el.overviewStrip.classList.toggle('has-live', hasLive);
    el.overviewTotalTime.textContent = formatDuration(grandTotalSecs);
    el.overviewTodayTime.textContent = formatShortHours(todaySecs);
    el.overviewGamesCount.textContent = `${lastGames.length} ${lastGames.length === 1 ? 'game' : 'games'}`;
    el.overviewSessionsCount.textContent = `${totalSessions} logged`;
    el.overviewAvgSession.textContent =
        totalSessions > 0 ? formatShortHours(avgSessionSecs) : '0m';

    renderInteractiveSparkbar(
        el.activitySparkbar,
        el.overview14dLabel,
        el.overview14dTotal,
        days
    );
}

function renderGamesView() {
    const nowSecs = Math.floor(Date.now() / 1000);
    renderHeaderState();
    renderOverview(nowSecs);

    const orphanedEntries = Object.entries(lastOrphaned || {}).sort((a, b) =>
        a[0].localeCompare(b[0])
    );

    if (lastGames.length === 0 && orphanedEntries.length === 0) {
        const quickApps = runningProcesses.slice(0, 5);
        const quickHtml =
            quickApps.length > 0
                ? `
                <div class="empty-quick-apps">
                    <p class="empty-quick-label">Currently running apps (click to track)</p>
                    <div class="quick-pick-list">
                        ${quickApps
                            .map(
                                (exe) => `
                            <button type="button" class="quick-pick-row empty-quick-pick" data-exe="${escapeHtml(exe)}">
                                <span class="quick-pick-name">${escapeHtml(exe)}</span>
                                <span class="quick-pick-action">Track</span>
                            </button>`
                            )
                            .join('')}
                    </div>
                </div>`
                : '';

        el.gameList.innerHTML = `
            <div class="empty-panel">
                <div class="empty-icon" aria-hidden="true">
                    <svg width="64" height="64"><use href="#ic-brand"/></svg>
                </div>
                <h2 class="empty-title">Track your first game</h2>
                <p class="empty-desc">Add a game executable and the background tracker will automatically log every play session.</p>
                <button type="button" id="empty-add-game-btn" class="btn-primary">
                    <svg width="15" height="15" aria-hidden="true"><use href="#ic-plus"/></svg>
                    <span>Add game</span>
                </button>
                ${quickHtml}
            </div>
        `;
        attachGamesEvents();
        return;
    }

    // Enrich games with metrics
    const enriched = lastGames.map((game) => ({
        game,
        metrics: getGameMetrics(game, nowSecs),
    }));

    const maxPlaytime = Math.max(1, ...enriched.map((item) => item.metrics.totalSecs));
    const sumPlaytime = Math.max(
        1,
        enriched.reduce((acc, item) => acc + item.metrics.totalSecs, 0)
    );

    // Filter
    const q = searchQuery.trim().toLowerCase();
    const matchesQuery = ({ game }) =>
        !q ||
        game.name.toLowerCase().includes(q) ||
        game.executable.toLowerCase().includes(q);

    const sortEntries = (list) =>
        list.sort((a, b) => {
            if (gameSort === 'status') {
                if (a.metrics.isRunning !== b.metrics.isRunning) {
                    return a.metrics.isRunning ? -1 : 1;
                }
                return b.metrics.totalSecs - a.metrics.totalSecs;
            }
            if (gameSort === 'recent') {
                if (a.metrics.isRunning !== b.metrics.isRunning) {
                    return a.metrics.isRunning ? -1 : 1;
                }
                return b.metrics.lastPlayedMs - a.metrics.lastPlayedMs;
            }
            if (gameSort === 'name') {
                return a.game.name.localeCompare(b.game.name, undefined, { sensitivity: 'base' });
            }
            // Default: playtime (most played first)
            if (b.metrics.totalSecs !== a.metrics.totalSecs) {
                return b.metrics.totalSecs - a.metrics.totalSecs;
            }
            return a.game.name.localeCompare(b.game.name, undefined, { sensitivity: 'base' });
        });

    const filteredActive = sortEntries(
        enriched.filter((item) => !item.game.archived && matchesQuery(item))
    );
    const filteredArchived = sortEntries(
        enriched.filter((item) => item.game.archived && matchesQuery(item))
    );

    const renderGameRow = ({ game, metrics }) => {
        const isArchived = Boolean(game.archived);
        const sharePct =
            metrics.totalSecs > 0
                ? Math.max(4, Math.round((metrics.totalSecs / maxPlaytime) * 100))
                : 0;
        const ofTotalPct =
            metrics.totalSecs > 0
                ? Math.max(1, Math.round((metrics.totalSecs / sumPlaytime) * 100))
                : 0;
        const sessionLabel =
            metrics.sessionCount === 1 ? '1 session' : `${metrics.sessionCount} sessions`;
        const lastPlayedText = metrics.isRunning
            ? `<span class="meta-live-elapsed tabular-nums" data-live-elapsed="${escapeHtml(game.id)}">Playing · ${formatDurationCompact(metrics.liveElapsedSecs)}</span>`
            : escapeHtml(
                  metrics.lastPlayedMs
                      ? formatRelativeLastPlayed(new Date(metrics.lastPlayedMs))
                      : 'No sessions yet'
              );
        const rowClass = [
            'game-row',
            metrics.isRunning ? 'is-running' : '',
            isArchived ? 'is-archived' : '',
        ]
            .filter(Boolean)
            .join(' ');
        const barClass = [
            'playtime-bar-fill',
            metrics.isRunning ? 'is-running' : '',
            isArchived ? 'is-archived' : '',
        ]
            .filter(Boolean)
            .join(' ');

        const archiveActionBtn = isArchived
            ? `<button type="button" class="row-icon-btn accent unarchive-game-btn" data-id="${escapeHtml(game.id)}" title="Unarchive game (resume tracking)" aria-label="Unarchive ${escapeHtml(game.name)}">
                   <svg width="15" height="15"><use href="#ic-unarchive"/></svg>
               </button>`
            : `<button type="button" class="row-icon-btn archive-game-btn" data-id="${escapeHtml(game.id)}" title="Archive game (pause tracking)" aria-label="Archive ${escapeHtml(game.name)}">
                   <svg width="15" height="15"><use href="#ic-archive"/></svg>
               </button>`;

        return `
            <div class="${rowClass}" data-game-id="${escapeHtml(game.id)}">
                <button type="button" class="game-row-main open-sessions-trigger" data-id="${escapeHtml(game.id)}">
                    <span class="game-info">
                        <span class="game-title-line">
                            <span class="game-title" title="${escapeHtml(game.name)}">${escapeHtml(game.name)}</span>
                            ${
                                metrics.isRunning
                                    ? '<span class="inline-live-text"><span class="live-dot" aria-hidden="true"></span>Running</span>'
                                    : ''
                            }
                            ${isArchived ? '<span class="archived-badge">Archived</span>' : ''}
                        </span>
                        <span class="game-meta">
                            <span class="meta-exe" title="${escapeHtml(game.executable)}">${escapeHtml(game.executable)}</span>
                            <span class="meta-sep meta-exe-sep" aria-hidden="true">·</span>
                            <span class="tabular-nums">${sessionLabel}</span>
                            <span class="meta-sep" aria-hidden="true">·</span>
                            ${lastPlayedText}
                        </span>
                    </span>
                    <span class="game-playtime-col">
                        <span class="game-total-time tabular-nums" data-live-total="${escapeHtml(game.id)}">${formatDuration(metrics.totalSecs)}</span>
                        <span class="game-bar-row" aria-hidden="true">
                            ${ofTotalPct > 0 ? `<span class="game-share-pct tabular-nums">${ofTotalPct}%</span>` : ''}
                            <span class="playtime-bar-track">
                                <span class="${barClass}" style="width:${sharePct}%"></span>
                            </span>
                        </span>
                    </span>
                </button>
                <div class="game-row-actions">
                    ${archiveActionBtn}
                    <button type="button" class="row-icon-btn edit-game-btn" data-id="${escapeHtml(game.id)}" title="Edit game" aria-label="Edit ${escapeHtml(game.name)}">
                        <svg width="15" height="15"><use href="#ic-edit"/></svg>
                    </button>
                    <button type="button" class="row-icon-btn danger remove-game-btn" data-id="${escapeHtml(game.id)}" title="Remove game" aria-label="Remove ${escapeHtml(game.name)}">
                        <svg width="15" height="15"><use href="#ic-trash"/></svg>
                    </button>
                    <span class="row-chevron" aria-hidden="true">
                        <svg width="16" height="16"><use href="#ic-chevron-right"/></svg>
                    </span>
                </div>
            </div>
        `;
    };

    let html = '';

    if (filteredActive.length > 0) {
        html += `<div class="ledger-panel">${filteredActive.map(renderGameRow).join('')}</div>`;
    }

    if (filteredArchived.length > 0) {
        const shouldOpen = Boolean(q) || archivedSectionOpen;
        html += `
            <details id="archived-games-section" class="archived-section"${shouldOpen ? ' open' : ''}>
                <summary class="archived-section-toggle">
                    <span class="archived-toggle-left">
                        <span class="archived-chevron" aria-hidden="true">
                            <svg width="15" height="15"><use href="#ic-chevron-right"/></svg>
                        </span>
                        <h2 class="section-heading">Archived games</h2>
                        <span class="archived-count-pill tabular-nums">${filteredArchived.length}</span>
                    </span>
                    <span class="section-subtext">Paused · Not tracked even when running</span>
                </summary>
                <div class="ledger-panel">${filteredArchived.map(renderGameRow).join('')}</div>
            </details>
        `;
    }

    if (lastGames.length > 0 && q && filteredActive.length === 0 && filteredArchived.length === 0) {
        html += `
            <div class="empty-panel">
                <p class="empty-title">No games match "${escapeHtml(searchQuery.trim())}"</p>
                <p class="empty-desc">Try searching by game title or executable filename.</p>
                <button type="button" id="clear-search-empty-btn" class="btn-secondary">Clear filter</button>
            </div>
        `;
    }

    const filteredOrphaned = q
        ? orphanedEntries.filter(([id]) => id.toLowerCase().includes(q))
        : orphanedEntries;

    if (filteredOrphaned.length > 0) {
        html += `
            <section class="section-block" aria-label="Removed games with saved history">
                <div class="section-heading-row">
                    <h2 class="section-heading">Removed games</h2>
                    <span class="section-subtext">Saved session history without an active tracking rule</span>
                </div>
                <div class="ledger-panel">
                    ${filteredOrphaned
                        .map(([gameId, list]) => {
                            const totalSecs = (list || []).reduce(
                                (acc, s) => acc + Math.max(0, Number(s.duration_secs) || 0),
                                0
                            );
                            const count = (list || []).length;
                            return `
                                <div class="game-row" data-game-id="${escapeHtml(gameId)}">
                                    <button type="button" class="game-row-main open-sessions-trigger" data-id="${escapeHtml(gameId)}" data-orphaned="1">
                                        <span class="game-info">
                                            <span class="game-title-line">
                                                <span class="game-title is-orphaned">${escapeHtml(gameId)}</span>
                                            </span>
                                            <span class="game-meta">
                                                <span>${count} ${count === 1 ? 'session' : 'sessions'}</span>
                                                <span class="meta-sep" aria-hidden="true">·</span>
                                                <span>Read-only history</span>
                                            </span>
                                        </span>
                                        <span class="game-playtime-col">
                                            <span class="game-total-time tabular-nums">${formatDuration(totalSecs)}</span>
                                        </span>
                                    </button>
                                    <div class="game-row-actions">
                                        <button type="button" class="row-icon-btn danger delete-orphaned-btn" data-id="${escapeHtml(gameId)}" title="Delete saved history" aria-label="Delete history for ${escapeHtml(gameId)}">
                                            <svg width="15" height="15"><use href="#ic-trash"/></svg>
                                        </button>
                                        <span class="row-chevron" aria-hidden="true">
                                            <svg width="16" height="16"><use href="#ic-chevron-right"/></svg>
                                        </span>
                                    </div>
                                </div>
                            `;
                        })
                        .join('')}
                </div>
            </section>
        `;
    }

    el.gameList.innerHTML = html;
    attachGamesEvents();
}

function syncDetailTabsUi() {
    const isSessions = view.tab === 'sessions';
    el.tabOverviewBtn?.classList.toggle('is-active', !isSessions);
    el.tabOverviewBtn?.setAttribute('aria-selected', String(!isSessions));
    el.tabSessionsBtn?.classList.toggle('is-active', isSessions);
    el.tabSessionsBtn?.setAttribute('aria-selected', String(isSessions));
    el.gameOverviewSection?.classList.toggle('hidden', isSessions);
    el.gameSessionsSection?.classList.toggle('hidden', !isSessions);
}

function buildSessionRowHtml({ session, origIndex, startDate }, { readOnly, longestSecs, totalCount, includeDayPrefix = false }) {
    const dur = Math.max(0, Number(session.duration_secs) || 0);
    const highlightLongest = totalCount > 1 && longestSecs >= 60;
    const isLongest = highlightLongest && dur === longestSecs;
    const { startLabel, endLabel, crossesMidnight } = formatSessionRangeParts(
        session.start,
        session.end
    );
    const timeOfDay = isNaN(startDate.getTime()) ? '' : getTimeOfDayLabel(startDate);
    const subParts = [];
    if (includeDayPrefix && !isNaN(startDate.getTime())) {
        subParts.push(escapeHtml(formatDayHeading(startDate)));
    }
    if (timeOfDay) subParts.push(escapeHtml(timeOfDay));
    if (crossesMidnight) subParts.push('Overnight');
    if (isLongest) {
        subParts.push('<span class="session-submeta-highlight">Longest run</span>');
    }

    const fullTip = `${new Date(session.start).toLocaleString()} to ${
        session.end ? new Date(session.end).toLocaleString() : 'Ongoing'
    }`;
    const timelineHtml = buildDayTimelineHtml(session.start, session.end, isLongest);

    const mainContent = `
        <span class="session-time-col">
            <span class="session-range tabular-nums" title="${escapeHtml(fullTip)}">${escapeHtml(startLabel)}<span class="session-range-sep">→</span>${escapeHtml(endLabel)}</span>
            <span class="session-submeta">${subParts.join(' · ')}</span>
        </span>
        ${timelineHtml}
        <span class="session-duration-val tabular-nums">${formatDuration(dur)}</span>
    `;

    if (readOnly) {
        return `
            <div class="session-row" data-index="${origIndex}">
                <div class="session-row-main">${mainContent}</div>
            </div>
        `;
    }

    return `
        <div class="session-row" data-index="${origIndex}">
            <button type="button" class="session-row-main edit-session-trigger" data-index="${origIndex}" title="Click to edit session">
                ${mainContent}
            </button>
            <div class="session-row-actions">
                <button type="button" class="row-icon-btn edit-session-btn" data-index="${origIndex}" title="Edit session" aria-label="Edit session">
                    <svg width="15" height="15"><use href="#ic-edit"/></svg>
                </button>
                <button type="button" class="row-icon-btn danger delete-session-btn" data-index="${origIndex}" title="Delete session" aria-label="Delete session">
                    <svg width="15" height="15"><use href="#ic-trash"/></svg>
                </button>
            </div>
        </div>
    `;
}

function renderOverviewRecentSessions(sessions, { readOnly, longestSecs }) {
    if (!el.overviewRecentList) return;
    const totalCount = (sessions || []).length;

    if (el.openAllSessionsBtn) {
        el.openAllSessionsBtn.classList.toggle('hidden', totalCount === 0);
        if (el.openAllSessionsLabel) {
            el.openAllSessionsLabel.textContent =
                totalCount === 1 ? 'View session history' : `View all ${totalCount} sessions`;
        }
    }

    if (totalCount === 0) {
        el.overviewRecentList.innerHTML = `
            <div class="empty-panel">
                <p class="empty-title">No sessions recorded yet</p>
                <p class="empty-desc">${
                    readOnly
                        ? 'There are no saved sessions in this history.'
                        : 'Launch the game to track automatically, or log a manual session.'
                }</p>
                ${
                    readOnly
                        ? ''
                        : `<button type="button" id="overview-empty-log-session-btn" class="btn-primary">
                               <svg width="15" height="15" aria-hidden="true"><use href="#ic-plus"/></svg>
                               <span>Log session</span>
                           </button>`
                }
            </div>
        `;
        document.getElementById('overview-empty-log-session-btn')?.addEventListener('click', () => {
            openSessionDialog('add');
        });
        return;
    }

    const recent = sessions
        .map((session, origIndex) => ({
            session,
            origIndex,
            startDate: new Date(session.start),
        }))
        .sort((a, b) => b.startDate.getTime() - a.startDate.getTime())
        .slice(0, 3);

    const rowsHtml = recent
        .map((item) =>
            buildSessionRowHtml(item, {
                readOnly,
                longestSecs,
                totalCount,
                includeDayPrefix: true,
            })
        )
        .join('');

    el.overviewRecentList.innerHTML = `<div class="ledger-panel">${rowsHtml}</div>`;
    attachSessionRowEvents(el.overviewRecentList);
}

function renderSessionsView() {
    const nowSecs = Math.floor(Date.now() / 1000);
    renderHeaderState();
    syncDetailTabsUi();

    const { gameId, orphaned } = view;

    if (orphaned) {
        const list = lastOrphaned[gameId];
        if (!list) {
            goBackToGames();
            return;
        }

        let totalSecs = 0;
        let longestSecs = 0;
        for (const s of list) {
            const dur = Math.max(0, Number(s.duration_secs) || 0);
            totalSecs += dur;
            if (dur > longestSecs) longestSecs = dur;
        }
        const avgSecs = list.length > 0 ? Math.round(totalSecs / list.length) : 0;

        el.detailHero?.classList.remove('is-live', 'is-archived');
        el.sessionsTitle.textContent = gameId;
        el.detailLiveIndicator.classList.add('hidden');
        el.detailArchivedIndicator?.classList.add('hidden');
        el.detailExecText.textContent = 'Removed game · Read-only history';
        el.copyExecBtn.classList.add('hidden');
        el.detailArchiveGameBtn?.classList.add('hidden');
        el.detailEditGameBtn.classList.add('hidden');
        el.deleteOrphanedPageBtn.classList.remove('hidden');
        el.activeSessionBanner.classList.add('hidden');

        if (el.detailSessionsTabCount) el.detailSessionsTabCount.textContent = String(list.length);
        el.sessionsGameStrip?.classList.remove('is-live');
        if (el.sessionsContextTitle) el.sessionsContextTitle.textContent = gameId;
        el.sessionsContextLive?.classList.add('hidden');
        el.sessionsContextArchived?.classList.add('hidden');
        if (el.sessionsContextTotal) {
            el.sessionsContextTotal.removeAttribute('data-live-total');
            el.sessionsContextTotal.textContent = formatDuration(totalSecs);
        }

        el.sessionsTelemetry.innerHTML = `
            <div class="telemetry-cell">
                <span class="metric-label">Total playtime</span>
                <span class="telemetry-value tabular-nums">${formatDuration(totalSecs)}</span>
            </div>
            <div class="telemetry-cell">
                <span class="metric-label">Sessions</span>
                <span class="telemetry-value tabular-nums">${list.length}</span>
            </div>
            <div class="telemetry-cell">
                <span class="metric-label">Average</span>
                <span class="telemetry-value tabular-nums">${formatDurationCompact(avgSecs)}</span>
            </div>
            <div class="telemetry-cell">
                <span class="metric-label">Longest</span>
                <span class="telemetry-value tabular-nums">${formatDurationCompact(longestSecs)}</span>
            </div>
        `;

        renderInteractiveSparkbar(
            el.detailActivitySparkbar,
            el.detail14dLabel,
            el.detail14dTotal,
            computeLast14DaysActivity(nowSecs, gameId),
            {
                selectedKey: selectedSessionDayKey,
                onDayClick: toggleSessionDayFilter,
            }
        );
        renderOverviewRecentSessions(list, { readOnly: true, longestSecs: Math.max(1, longestSecs) });
        renderSessionsLedger(list, { readOnly: true, longestSecs: Math.max(1, longestSecs) });
        return;
    }

    const game = lastGames.find((g) => g.id === gameId);
    if (!game) {
        goBackToGames();
        return;
    }

    const metrics = getGameMetrics(game, nowSecs);
    const isArchived = Boolean(game.archived);

    el.detailHero?.classList.toggle('is-live', metrics.isRunning);
    el.detailHero?.classList.toggle('is-archived', isArchived);
    el.sessionsTitle.textContent = game.name;
    el.detailLiveIndicator.classList.toggle('hidden', !metrics.isRunning);
    el.detailArchivedIndicator?.classList.toggle('hidden', !isArchived);
    el.detailExecText.textContent = game.executable;
    el.copyExecBtn.classList.remove('hidden');
    el.detailArchiveGameBtn?.classList.remove('hidden');
    if (el.detailArchiveLabel) {
        el.detailArchiveLabel.textContent = isArchived ? 'Unarchive' : 'Archive';
    }
    if (el.detailArchiveGameBtn) {
        el.detailArchiveGameBtn.title = isArchived
            ? 'Unarchive game (resume tracking)'
            : 'Archive game (pause tracking)';
    }
    const archiveUse = el.detailArchiveIconSvg?.querySelector('use');
    if (archiveUse) {
        archiveUse.setAttribute('href', isArchived ? '#ic-unarchive' : '#ic-archive');
    }
    el.detailEditGameBtn.classList.remove('hidden');
    el.deleteOrphanedPageBtn.classList.add('hidden');

    if (el.detailSessionsTabCount) {
        el.detailSessionsTabCount.textContent = String(metrics.sessionCount);
    }
    el.sessionsGameStrip?.classList.toggle('is-live', metrics.isRunning);
    if (el.sessionsContextTitle) el.sessionsContextTitle.textContent = game.name;
    el.sessionsContextLive?.classList.toggle('hidden', !metrics.isRunning);
    el.sessionsContextArchived?.classList.toggle('hidden', !isArchived);
    if (el.sessionsContextElapsed) {
        el.sessionsContextElapsed.textContent = metrics.isRunning
            ? `Tracking · ${formatDuration(metrics.liveElapsedSecs)}`
            : 'Tracking';
    }
    if (el.sessionsContextTotal) {
        el.sessionsContextTotal.setAttribute('data-live-total', game.id);
        el.sessionsContextTotal.textContent = formatDuration(metrics.totalSecs);
    }

    if (metrics.isRunning && metrics.activeSession) {
        const startedAt = new Date(metrics.activeSession.start).toLocaleTimeString(undefined, {
            hour: 'numeric',
            minute: '2-digit',
        });
        el.activeSessionBanner.classList.remove('hidden');
        el.activeSessionStarted.textContent = `Active session started at ${startedAt}`;
        el.activeSessionElapsed.textContent = formatDuration(metrics.liveElapsedSecs);
    } else {
        el.activeSessionBanner.classList.add('hidden');
    }

    el.sessionsTelemetry.innerHTML = `
        <div class="telemetry-cell">
            <span class="metric-label">Total playtime</span>
            <span class="telemetry-value tabular-nums" data-live-total="${escapeHtml(game.id)}">${formatDuration(metrics.totalSecs)}</span>
        </div>
        <div class="telemetry-cell">
            <span class="metric-label">Sessions</span>
            <span class="telemetry-value tabular-nums">${metrics.sessionCount}</span>
        </div>
        <div class="telemetry-cell">
            <span class="metric-label">Average</span>
            <span class="telemetry-value tabular-nums">${metrics.sessionCount > 0 ? formatDurationCompact(metrics.avgSecs) : '0m'}</span>
        </div>
        <div class="telemetry-cell">
            <span class="metric-label">Longest</span>
            <span class="telemetry-value tabular-nums">${metrics.longestSecs > 0 ? formatDurationCompact(metrics.longestSecs) : '0m'}</span>
        </div>
    `;

    renderInteractiveSparkbar(
        el.detailActivitySparkbar,
        el.detail14dLabel,
        el.detail14dTotal,
        computeLast14DaysActivity(nowSecs, game.id),
        {
            selectedKey: selectedSessionDayKey,
            onDayClick: toggleSessionDayFilter,
        }
    );
    renderOverviewRecentSessions(metrics.sessions, {
        readOnly: false,
        longestSecs: Math.max(1, metrics.longestSecs),
    });
    renderSessionsLedger(metrics.sessions, {
        readOnly: false,
        longestSecs: Math.max(1, metrics.longestSecs),
    });
}

function toggleSessionDayFilter(dayKey) {
    selectedSessionDayKey = selectedSessionDayKey === dayKey ? null : dayKey;
    if (selectedSessionDayKey && view.name === 'sessions') {
        view.tab = 'sessions';
    }
    renderActiveView({ force: true });
    if (view.tab === 'sessions') {
        const scroller = document.getElementById('sessions-scroll');
        if (scroller) scroller.scrollTop = 0;
    }
}

function renderSessionsLedger(sessions, { readOnly, longestSecs }) {
    const totalCount = (sessions || []).length;

    // Sync day filter pill
    if (selectedSessionDayKey) {
        const [y, m, d] = selectedSessionDayKey.split('-').map(Number);
        const pillDate = new Date(y, (m || 1) - 1, d || 1);
        el.dayFilterPillLabel.textContent = formatDayHeading(pillDate);
        el.clearDayFilterBtn.classList.remove('hidden');
    } else {
        el.clearDayFilterBtn.classList.add('hidden');
    }

    if (totalCount === 0) {
        el.sessionsFilteredSummary.textContent = '';
        el.sessionsList.innerHTML = `
            <div class="empty-panel">
                <p class="empty-title">No sessions recorded yet</p>
                <p class="empty-desc">${
                    readOnly
                        ? 'There are no saved sessions in this history.'
                        : 'Launch the game to track automatically, or log a manual session.'
                }</p>
                ${
                    readOnly
                        ? ''
                        : `<button type="button" id="empty-log-session-btn" class="btn-primary">
                               <svg width="15" height="15" aria-hidden="true"><use href="#ic-plus"/></svg>
                               <span>Log session</span>
                           </button>`
                }
            </div>
        `;
        const emptyBtn = document.getElementById('empty-log-session-btn');
        if (emptyBtn) {
            emptyBtn.addEventListener('click', () => openSessionDialog('add'));
        }
        return;
    }

    // Pair every session with its original backend array index before filtering/sorting
    const nowMs = Date.now();
    const rangeCutoffMs =
        sessionRange === '7d'
            ? nowMs - 7 * 86400000
            : sessionRange === '30d'
              ? nowMs - 30 * 86400000
              : 0;

    let indexed = sessions.map((s, origIndex) => ({
        session: s,
        origIndex,
        startDate: new Date(s.start),
    }));

    if (selectedSessionDayKey) {
        indexed = indexed.filter(
            (item) =>
                !isNaN(item.startDate.getTime()) &&
                localDateKey(item.startDate) === selectedSessionDayKey
        );
    } else if (rangeCutoffMs > 0) {
        indexed = indexed.filter(
            (item) =>
                !isNaN(item.startDate.getTime()) && item.startDate.getTime() >= rangeCutoffMs
        );
    }

    const filteredSecs = indexed.reduce(
        (acc, item) => acc + Math.max(0, Number(item.session.duration_secs) || 0),
        0
    );
    if (selectedSessionDayKey || sessionRange !== 'all') {
        el.sessionsFilteredSummary.textContent = `${indexed.length} of ${totalCount} · ${formatShortHours(filteredSecs)}`;
    } else {
        el.sessionsFilteredSummary.textContent = `${totalCount} ${totalCount === 1 ? 'session' : 'sessions'}`;
    }

    if (indexed.length === 0) {
        el.sessionsList.innerHTML = `
            <div class="empty-panel">
                <p class="empty-title">No sessions in this timeframe</p>
                <p class="empty-desc">Switch back to All to see your complete session history.</p>
                <button type="button" id="reset-session-filters-btn" class="btn-secondary">Show all sessions</button>
            </div>
        `;
        document.getElementById('reset-session-filters-btn')?.addEventListener('click', () => {
            selectedSessionDayKey = null;
            sessionRange = 'all';
            const allRadio = el.sessionRangeGroup?.querySelector('input[value="all"]');
            if (allRadio) allRadio.checked = true;
            renderActiveView({ force: true });
        });
        return;
    }

    indexed.sort((a, b) => {
        const diff = a.startDate.getTime() - b.startDate.getTime();
        return sessionSort === 'newest' ? -diff : diff;
    });

    // Group by local calendar day
    const groups = [];
    const groupMap = new Map();
    for (const item of indexed) {
        const key = isNaN(item.startDate.getTime()) ? 'unknown' : localDateKey(item.startDate);
        let group = groupMap.get(key);
        if (!group) {
            const weekday =
                key === 'unknown'
                    ? ''
                    : item.startDate.toLocaleDateString(undefined, { weekday: 'long' });
            group = {
                key,
                label: key === 'unknown' ? 'Unknown date' : formatDayHeading(item.startDate),
                weekday,
                items: [],
                totalSecs: 0,
            };
            groupMap.set(key, group);
            groups.push(group);
        }
        group.items.push(item);
        group.totalSecs += Math.max(0, Number(item.session.duration_secs) || 0);
    }

    el.sessionsList.innerHTML = groups
        .map((group) => {
            const countLabel =
                group.items.length === 1 ? '1 session' : `${group.items.length} sessions`;
            const rowsHtml = group.items
                .map((item) =>
                    buildSessionRowHtml(item, {
                        readOnly,
                        longestSecs,
                        totalCount,
                    })
                )
                .join('');

            return `
                <section class="session-day-group">
                    <div class="session-day-header">
                        <span class="session-day-main">
                            <span class="session-day-label">${escapeHtml(group.label)}</span>
                            ${group.weekday ? `<span class="session-day-weekday">${escapeHtml(group.weekday)}</span>` : ''}
                        </span>
                        <span class="session-day-subtotal tabular-nums">${countLabel} · ${formatDurationCompact(group.totalSecs)}</span>
                    </div>
                    <div class="ledger-panel">${rowsHtml}</div>
                </section>
            `;
        })
        .join('');

    attachSessionRowEvents(el.sessionsList);
}

function updateLiveTimersOnly() {
    const activeSessions = lastState.active_sessions || {};
    if (Object.keys(activeSessions).length === 0) return;

    const nowSecs = Math.floor(Date.now() / 1000);

    // Update grand total in overview
    if (view.name === 'games' && !el.overviewStrip.classList.contains('hidden')) {
        let grandTotalSecs = 0;
        for (const game of lastGames) {
            grandTotalSecs += getGameMetrics(game, nowSecs).totalSecs;
        }
        for (const list of Object.values(lastOrphaned || {})) {
            for (const s of list || []) {
                grandTotalSecs += Math.max(0, Number(s.duration_secs) || 0);
            }
        }
        el.overviewTotalTime.textContent = formatDuration(grandTotalSecs);
        const days = computeLast14DaysActivity(nowSecs);
        el.overviewTodayTime.textContent = formatShortHours(days[days.length - 1]?.secs || 0);
    }

    // Update active game rows & detail view readouts in place
    for (const game of lastGames) {
        if (!activeSessions[game.id]) continue;
        const m = getGameMetrics(game, nowSecs);
        document.querySelectorAll(`[data-live-total="${CSS.escape(game.id)}"]`).forEach((node) => {
            node.textContent = formatDuration(m.totalSecs);
        });
        document.querySelectorAll(`[data-live-elapsed="${CSS.escape(game.id)}"]`).forEach((node) => {
            node.textContent = `Playing · ${formatDurationCompact(m.liveElapsedSecs)}`;
        });
        if (view.name === 'sessions' && !view.orphaned && view.gameId === game.id) {
            el.activeSessionElapsed.textContent = formatDuration(m.liveElapsedSecs);
            if (el.sessionsContextElapsed) {
                el.sessionsContextElapsed.textContent = `Tracking · ${formatDuration(m.liveElapsedSecs)}`;
            }
        }
    }
}

function renderActiveView({ force = false } = {}) {
    const fp = computeFingerprint();
    if (!force && fp === lastDataFingerprint) {
        updateLiveTimersOnly();
        return;
    }
    lastDataFingerprint = fp;

    if (view.name === 'sessions') {
        el.gamesView.classList.add('hidden');
        el.sessionsView.classList.remove('hidden');
        renderSessionsView();
    } else {
        el.sessionsView.classList.add('hidden');
        el.gamesView.classList.remove('hidden');
        renderGamesView();
    }
}

// ==========================================================================
// Navigation
// ==========================================================================

function setDetailTab(tab) {
    if (view.name !== 'sessions') return;
    const nextTab = tab === 'sessions' ? 'sessions' : 'overview';
    if (view.tab === nextTab) return;
    view = { ...view, tab: nextTab };
    syncDetailTabsUi();
    if (nextTab === 'sessions') {
        const scroller = document.getElementById('sessions-scroll');
        if (scroller) scroller.scrollTop = 0;
    } else if (el.gameOverviewSection) {
        el.gameOverviewSection.scrollTop = 0;
    }
}

function openSessions(gameId, orphaned = false, tab = 'overview') {
    sessionRange = 'all';
    selectedSessionDayKey = null;
    const allRadio = el.sessionRangeGroup?.querySelector('input[value="all"]');
    if (allRadio) allRadio.checked = true;
    view = {
        name: 'sessions',
        gameId,
        orphaned: Boolean(orphaned),
        tab: tab === 'sessions' ? 'sessions' : 'overview',
    };
    renderActiveView({ force: true });
    const scroller = document.getElementById('sessions-scroll');
    if (scroller) scroller.scrollTop = 0;
    if (el.gameOverviewSection) el.gameOverviewSection.scrollTop = 0;
}

function goBackToGames() {
    view = { name: 'games', gameId: null, orphaned: false, tab: 'overview' };
    renderActiveView({ force: true });
}

// ==========================================================================
// Event Binding for Dynamic Lists
// ==========================================================================

function attachGamesEvents() {
    const emptyAddBtn = document.getElementById('empty-add-game-btn');
    if (emptyAddBtn) {
        emptyAddBtn.addEventListener('click', () => openGameDialog('add'));
    }

    const clearSearchEmptyBtn = document.getElementById('clear-search-empty-btn');
    if (clearSearchEmptyBtn) {
        clearSearchEmptyBtn.addEventListener('click', () => {
            searchQuery = '';
            el.gameSearchInput.value = '';
            updateSearchChrome();
            renderActiveView({ force: true });
            el.gameSearchInput.focus();
        });
    }

    el.gameList.querySelectorAll('.empty-quick-pick').forEach((btn) => {
        btn.addEventListener('click', () => {
            const exe = btn.getAttribute('data-exe') || '';
            openGameDialog('add', { prefillExe: exe });
        });
    });

    el.gameList.querySelectorAll('.open-sessions-trigger').forEach((btn) => {
        btn.addEventListener('click', () => {
            const id = btn.getAttribute('data-id');
            const orphaned = btn.getAttribute('data-orphaned') === '1';
            if (id) openSessions(id, orphaned);
        });
    });

    const archivedDetails = document.getElementById('archived-games-section');
    if (archivedDetails) {
        archivedDetails.addEventListener('toggle', () => {
            if (!searchQuery.trim()) {
                archivedSectionOpen = archivedDetails.open;
                localStorage.setItem('gtt-archived-open', String(archivedSectionOpen));
            }
        });
    }

    el.gameList.querySelectorAll('.archive-game-btn').forEach((btn) => {
        btn.addEventListener('click', async (e) => {
            e.stopPropagation();
            const id = btn.getAttribute('data-id');
            const game = lastGames.find((g) => g.id === id);
            if (game) await toggleGameArchived(game, true);
        });
    });

    el.gameList.querySelectorAll('.unarchive-game-btn').forEach((btn) => {
        btn.addEventListener('click', async (e) => {
            e.stopPropagation();
            const id = btn.getAttribute('data-id');
            const game = lastGames.find((g) => g.id === id);
            if (game) await toggleGameArchived(game, false);
        });
    });

    el.gameList.querySelectorAll('.edit-game-btn').forEach((btn) => {
        btn.addEventListener('click', (e) => {
            e.stopPropagation();
            const id = btn.getAttribute('data-id');
            const game = lastGames.find((g) => g.id === id);
            if (game) openGameDialog('edit', { game });
        });
    });

    el.gameList.querySelectorAll('.remove-game-btn').forEach((btn) => {
        btn.addEventListener('click', async (e) => {
            e.stopPropagation();
            const id = btn.getAttribute('data-id');
            const game = lastGames.find((g) => g.id === id);
            if (!game) return;
            const sessionCount = (lastSessionsMap[game.id] || []).length;
            const detailText =
                sessionCount > 0
                    ? `This stops tracking ${game.executable} and permanently removes ${sessionCount} recorded ${sessionCount === 1 ? 'session' : 'sessions'}.`
                    : `This stops tracking ${game.executable}.`;
            const confirmed = await askConfirmation({
                title: `Remove ${game.name}?`,
                message: detailText,
                confirmLabel: 'Remove game',
            });
            if (!confirmed) return;
            try {
                await invoke('remove_game', { id: game.id });
                showToast(`Removed ${game.name}`);
                await loadData({ force: true });
            } catch (err) {
                showToast(`Failed to remove game: ${err}`, { variant: 'error' });
            }
        });
    });

    el.gameList.querySelectorAll('.delete-orphaned-btn').forEach((btn) => {
        btn.addEventListener('click', async (e) => {
            e.stopPropagation();
            const id = btn.getAttribute('data-id');
            if (!id) return;
            await handleDeleteOrphaned(id, false);
        });
    });
}

function attachSessionRowEvents(container) {
    if (!container) return;
    container.querySelectorAll('.edit-session-trigger, .edit-session-btn').forEach((btn) => {
        btn.addEventListener('click', (e) => {
            e.stopPropagation();
            const idx = parseInt(btn.getAttribute('data-index') || '-1', 10);
            if (idx >= 0) openSessionDialog('edit', idx);
        });
    });

    container.querySelectorAll('.delete-session-btn').forEach((btn) => {
        btn.addEventListener('click', async () => {
            const idx = parseInt(btn.getAttribute('data-index') || '-1', 10);
            if (idx < 0) return;
            const list = lastSessionsMap[view.gameId] || [];
            const sess = list[idx];
            const summary = sess
                ? `${formatDayHeading(new Date(sess.start))}, ${formatDuration(sess.duration_secs)}`
                : 'this session';
            const confirmed = await askConfirmation({
                title: 'Delete session?',
                message: `Permanently delete the recorded session (${summary})? This cannot be undone.`,
                confirmLabel: 'Delete session',
            });
            if (!confirmed) return;
            try {
                await invoke('delete_session', { gameId: view.gameId, index: idx });
                showToast('Session deleted');
                await loadData({ force: true });
            } catch (err) {
                showToast(`Failed to delete session: ${err}`, { variant: 'error' });
            }
        });
    });
}

async function toggleGameArchived(game, archived) {
    try {
        await invoke('set_game_archived', { id: game.id, archived });
        showToast(
            archived
                ? `Archived ${game.name} — tracking paused`
                : `Unarchived ${game.name} — tracking resumed`
        );
        await loadData({ force: true });
    } catch (err) {
        showToast(
            `Failed to ${archived ? 'archive' : 'unarchive'} game: ${err}`,
            { variant: 'error' }
        );
    }
}

async function handleDeleteOrphaned(gameId, returnHome) {
    const count = (lastOrphaned[gameId] || []).length;
    const confirmed = await askConfirmation({
        title: `Delete all history for "${gameId}"?`,
        message: `This permanently deletes ${count} saved ${count === 1 ? 'session' : 'sessions'} for this removed game.`,
        confirmLabel: 'Delete all sessions',
    });
    if (!confirmed) return;
    try {
        await invoke('remove_orphaned_session', { gameId });
        showToast(`Deleted saved history for ${gameId}`);
        if (returnHome) goBackToGames();
        await loadData({ force: true });
    } catch (err) {
        showToast(`Failed to delete history: ${err}`, { variant: 'error' });
    }
}

// ==========================================================================
// Confirm Dialog
// ==========================================================================

setupDialogBehavior(el.confirmDialog, () => {
    if (confirmResolver) {
        const resolve = confirmResolver;
        confirmResolver = null;
        resolve(false);
    }
});

function askConfirmation({ title, message, confirmLabel = 'Delete' }) {
    el.confirmDialogTitle.textContent = title;
    el.confirmDialogMessage.textContent = message;
    el.acceptConfirmBtn.textContent = confirmLabel;

    return new Promise((resolve) => {
        confirmResolver = resolve;
        el.confirmDialog.showModal();
        el.cancelConfirmBtn.focus();
    });
}

el.acceptConfirmBtn.addEventListener('click', () => {
    const resolve = confirmResolver;
    confirmResolver = null;
    closeTopLayer(el.confirmDialog);
    if (resolve) resolve(true);
});

el.cancelConfirmBtn.addEventListener('click', () => closeTopLayer(el.confirmDialog));
el.closeConfirmDialogBtn.addEventListener('click', () => closeTopLayer(el.confirmDialog));

// ==========================================================================
// Add / Edit Game Dialog + Accessible Running Process Combobox
// ==========================================================================

setupDialogBehavior(el.gameDialog, () => {
    hideCombobox();
    editingGameId = null;
});

function setGameFormError(msg) {
    if (!msg) {
        el.gameFormError.textContent = '';
        el.gameFormError.classList.add('hidden');
    } else {
        el.gameFormError.textContent = msg;
        el.gameFormError.classList.remove('hidden');
    }
}

function renderQuickPickApps() {
    const trackedLower = new Set(
        lastGames.filter((g) => !g.archived).map((g) => g.executable.toLowerCase())
    );
    const candidates = runningProcesses
        .filter((exe) => !trackedLower.has(exe.toLowerCase()))
        .slice(0, 5);

    if (candidates.length === 0 || gameDialogMode !== 'add') {
        el.runningQuickPick.classList.add('hidden');
        return;
    }

    el.runningQuickPick.classList.remove('hidden');
    el.runningQuickList.innerHTML = candidates
        .map(
            (exe) => `
            <button type="button" class="quick-pick-row modal-quick-pick" data-exe="${escapeHtml(exe)}">
                <span class="quick-pick-name">${escapeHtml(exe)}</span>
                <span class="quick-pick-action">Use</span>
            </button>`
        )
        .join('');

    el.runningQuickList.querySelectorAll('.modal-quick-pick').forEach((btn) => {
        btn.addEventListener('click', () => {
            const exe = btn.getAttribute('data-exe') || '';
            pickExecutable(exe);
        });
    });
}

function pickExecutable(exe) {
    el.gameExecInput.value = exe;
    if (gameDialogMode === 'add' && !el.gameNameInput.value.trim()) {
        el.gameNameInput.value = suggestNameFromExe(exe);
    }
    hideCombobox();
    setGameFormError('');
    if (!el.gameNameInput.value.trim()) {
        el.gameNameInput.focus();
    } else {
        el.submitGameDialogBtn.focus();
    }
}

function openCombobox() {
    const query = (el.gameExecInput.value || '').trim().toLowerCase();
    const orderMap = new Map();
    runningProcesses.forEach((name, idx) => {
        const lower = name.toLowerCase();
        if (!orderMap.has(lower)) orderMap.set(lower, idx);
    });

    let candidates = runningProcesses.slice();
    if (query) {
        candidates = candidates.filter((p) => p.toLowerCase().includes(query));
        candidates.sort((a, b) => {
            const al = a.toLowerCase();
            const bl = b.toLowerCase();
            const aStarts = al.startsWith(query) ? 0 : 1;
            const bStarts = bl.startsWith(query) ? 0 : 1;
            if (aStarts !== bStarts) return aStarts - bStarts;
            return (orderMap.get(al) ?? 9999) - (orderMap.get(bl) ?? 9999);
        });
    }

    comboboxCandidates = candidates.slice(0, 60);
    comboboxActiveIdx = comboboxCandidates.length > 0 ? 0 : -1;
    renderComboboxMenu();
    el.execAutocompleteList.classList.remove('hidden');
    el.gameExecInput.setAttribute('aria-expanded', 'true');
}

function renderComboboxMenu() {
    if (comboboxCandidates.length === 0) {
        el.execAutocompleteList.innerHTML =
            '<div class="combobox-empty">No matching running non-system apps</div>';
        return;
    }

    el.execAutocompleteList.innerHTML = comboboxCandidates
        .map(
            (exe, idx) => `
            <div
                class="combobox-option${idx === comboboxActiveIdx ? ' is-active' : ''}"
                role="option"
                aria-selected="${idx === comboboxActiveIdx ? 'true' : 'false'}"
                data-value="${escapeHtml(exe)}"
                data-idx="${idx}"
            >
                <span>${escapeHtml(exe)}</span>
                <span class="combobox-option-status">Running</span>
            </div>`
        )
        .join('');

    el.execAutocompleteList.querySelectorAll('.combobox-option').forEach((opt) => {
        opt.addEventListener('mousedown', (e) => {
            e.preventDefault();
            const exe = opt.getAttribute('data-value') || '';
            pickExecutable(exe);
        });
    });

    const activeOpt = el.execAutocompleteList.querySelector('.combobox-option.is-active');
    if (activeOpt) {
        activeOpt.scrollIntoView({ block: 'nearest' });
    }
}

function hideCombobox() {
    el.execAutocompleteList.classList.add('hidden');
    el.gameExecInput.setAttribute('aria-expanded', 'false');
    comboboxActiveIdx = -1;
}

async function openGameDialog(mode, { game = null, prefillExe = '' } = {}) {
    gameDialogMode = mode;
    setGameFormError('');
    hideCombobox();

    if (mode === 'edit' && game) {
        editingGameId = game.id;
        el.gameDialogTitle.textContent = 'Edit game';
        el.submitGameDialogBtn.textContent = 'Save changes';
        el.gameNameInput.value = game.name;
        el.gameExecInput.value = game.executable;
    } else {
        editingGameId = null;
        el.gameDialogTitle.textContent = 'Add game';
        el.submitGameDialogBtn.textContent = 'Add game';
        el.gameNameInput.value = prefillExe ? suggestNameFromExe(prefillExe) : '';
        el.gameExecInput.value = prefillExe || '';
    }

    el.gameDialog.showModal();
    el.gameNameInput.focus();
    if (prefillExe) {
        el.gameNameInput.select();
    }

    await loadRunningProcesses();
    renderQuickPickApps();
}

el.gameExecInput.addEventListener('focus', () => openCombobox());
el.gameExecInput.addEventListener('input', () => {
    setGameFormError('');
    openCombobox();
});
el.gameExecInput.addEventListener('blur', () => {
    setTimeout(() => hideCombobox(), 140);
});
el.gameExecInput.addEventListener('keydown', (e) => {
    const isOpen = !el.execAutocompleteList.classList.contains('hidden');
    if (e.key === 'Escape' && isOpen) {
        // Capture Esc so the combobox closes without dismissing the parent <dialog>
        e.preventDefault();
        e.stopPropagation();
        hideCombobox();
        return;
    }
    if (e.key === 'ArrowDown') {
        e.preventDefault();
        if (!isOpen) {
            openCombobox();
        } else if (comboboxCandidates.length > 0) {
            comboboxActiveIdx = (comboboxActiveIdx + 1) % comboboxCandidates.length;
            renderComboboxMenu();
        }
    } else if (e.key === 'ArrowUp' && isOpen && comboboxCandidates.length > 0) {
        e.preventDefault();
        comboboxActiveIdx =
            (comboboxActiveIdx - 1 + comboboxCandidates.length) % comboboxCandidates.length;
        renderComboboxMenu();
    } else if (e.key === 'Enter' && isOpen && comboboxActiveIdx >= 0 && comboboxCandidates[comboboxActiveIdx]) {
        e.preventDefault();
        pickExecutable(comboboxCandidates[comboboxActiveIdx]);
    }
});

el.execDropdownBtn.addEventListener('mousedown', (e) => e.preventDefault());
el.execDropdownBtn.addEventListener('click', () => {
    if (el.execAutocompleteList.classList.contains('hidden')) {
        el.gameExecInput.focus();
        openCombobox();
    } else {
        hideCombobox();
    }
});

el.refreshExeBtn.addEventListener('click', async () => {
    await loadRunningProcesses();
    renderQuickPickApps();
    el.gameExecInput.focus();
    openCombobox();
});

el.closeGameDialogBtn.addEventListener('click', () => closeTopLayer(el.gameDialog));
el.cancelGameDialogBtn.addEventListener('click', () => closeTopLayer(el.gameDialog));

el.gameDialogForm.addEventListener('submit', async (e) => {
    e.preventDefault();
    const name = el.gameNameInput.value.trim();
    const executable = el.gameExecInput.value.trim();
    setGameFormError('');

    if (!name || !executable) {
        setGameFormError('Enter both a game name and an executable filename.');
        return;
    }

    el.submitGameDialogBtn.disabled = true;
    try {
        if (gameDialogMode === 'edit' && editingGameId) {
            await invoke('update_game', { id: editingGameId, name, executable });
            await closeTopLayer(el.gameDialog);
            showToast(`Updated ${name}`);
        } else {
            await invoke('add_game', { name, executable });
            await closeTopLayer(el.gameDialog);
            showToast(`Added ${name}`);
        }
        await loadData({ force: true });
    } catch (err) {
        setGameFormError(String(err));
    } finally {
        el.submitGameDialogBtn.disabled = false;
    }
});

// ==========================================================================
// Add / Edit Session Dialog
// ==========================================================================

setupDialogBehavior(el.sessionDialog, () => {
    editingSessionIndex = null;
});

function setSessionFormError(msg) {
    if (!msg) {
        el.sessionFormError.textContent = '';
        el.sessionFormError.classList.add('hidden');
    } else {
        el.sessionFormError.textContent = msg;
        el.sessionFormError.classList.remove('hidden');
    }
}

function updateSessionPreview() {
    const startVal = el.sessionStartInput.value;
    const endVal = el.sessionEndInput.value;

    el.sessionPreviewBar.classList.remove('is-valid', 'is-invalid');

    if (!startVal) {
        el.sessionPreviewText.textContent = 'Select a start time or pick a quick duration above';
        return;
    }

    const startDate = new Date(startVal);
    if (isNaN(startDate.getTime())) {
        el.sessionPreviewBar.classList.add('is-invalid');
        el.sessionPreviewText.textContent = 'Start time is invalid';
        return;
    }

    if (!endVal) {
        el.sessionPreviewBar.classList.add('is-valid');
        el.sessionPreviewText.textContent = 'Ongoing session (no end time)';
        return;
    }

    const endDate = new Date(endVal);
    if (isNaN(endDate.getTime())) {
        el.sessionPreviewBar.classList.add('is-invalid');
        el.sessionPreviewText.textContent = 'End time is invalid';
        return;
    }

    const diffSecs = Math.floor((endDate.getTime() - startDate.getTime()) / 1000);
    if (diffSecs < 0) {
        el.sessionPreviewBar.classList.add('is-invalid');
        el.sessionPreviewText.textContent = 'End time must be after start time';
        return;
    }

    el.sessionPreviewBar.classList.add('is-valid');
    el.sessionPreviewText.textContent = `Session duration: ${formatDuration(diffSecs)}`;
}

function recalcStartFromDuration() {
    const h = Math.max(0, parseInt(el.sessionHoursInput.value || '0', 10) || 0);
    const m = Math.max(0, parseInt(el.sessionMinsInput.value || '0', 10) || 0);
    if (h === 0 && m === 0) {
        updateSessionPreview();
        return;
    }

    let endDate = el.sessionEndInput.value ? new Date(el.sessionEndInput.value) : new Date();
    if (isNaN(endDate.getTime())) {
        endDate = new Date();
        el.sessionEndInput.value = toLocalDatetimeValue(endDate.toISOString());
    }

    const startDate = new Date(endDate.getTime() - (h * 3600 + m * 60) * 1000);
    el.sessionStartInput.value = toLocalDatetimeValue(startDate.toISOString());
    updateSessionPreview();
}

function clearPresetSelection() {
    el.sessionDialog.querySelectorAll('.preset-btn').forEach((b) => {
        b.classList.remove('is-selected');
    });
}

function openSessionDialog(mode, index = null) {
    sessionDialogMode = mode;
    editingSessionIndex = index;
    setSessionFormError('');
    clearPresetSelection();

    if (mode === 'edit' && index !== null) {
        const list = lastSessionsMap[view.gameId] || [];
        const sess = list[index];
        if (!sess) return;

        el.sessionDialogTitle.textContent = 'Edit session';
        el.submitSessionDialogBtn.textContent = 'Save changes';
        el.sessionDurationHelper.classList.add('hidden');
        el.sessionStartInput.value = toLocalDatetimeValue(sess.start);
        el.sessionEndInput.value = toLocalDatetimeValue(sess.end);
    } else {
        el.sessionDialogTitle.textContent = 'Log session';
        el.submitSessionDialogBtn.textContent = 'Log session';
        el.sessionDurationHelper.classList.remove('hidden');

        const now = new Date();
        const oneHourAgo = new Date(now.getTime() - 3600 * 1000);
        el.sessionEndInput.value = toLocalDatetimeValue(now.toISOString());
        el.sessionStartInput.value = toLocalDatetimeValue(oneHourAgo.toISOString());
        el.sessionHoursInput.value = '1';
        el.sessionMinsInput.value = '0';
        const oneHrPreset = el.sessionDialog.querySelector('.preset-btn[data-mins="60"]');
        if (oneHrPreset) oneHrPreset.classList.add('is-selected');
    }

    updateSessionPreview();
    el.sessionDialog.showModal();
    if (mode === 'edit') {
        el.sessionStartInput.focus();
    } else {
        el.sessionHoursInput.focus();
        el.sessionHoursInput.select();
    }
}

el.sessionDialog.querySelectorAll('.preset-btn').forEach((btn) => {
    btn.addEventListener('click', () => {
        const totalMins = parseInt(btn.getAttribute('data-mins') || '0', 10);
        clearPresetSelection();
        btn.classList.add('is-selected');
        el.sessionHoursInput.value = String(Math.floor(totalMins / 60));
        el.sessionMinsInput.value = String(totalMins % 60);
        recalcStartFromDuration();
    });
});

el.sessionHoursInput.addEventListener('input', () => {
    clearPresetSelection();
    recalcStartFromDuration();
});

el.sessionMinsInput.addEventListener('input', () => {
    clearPresetSelection();
    recalcStartFromDuration();
});

el.sessionStartInput.addEventListener('input', () => {
    clearPresetSelection();
    setSessionFormError('');
    updateSessionPreview();
});

el.sessionEndInput.addEventListener('input', () => {
    setSessionFormError('');
    if (sessionDialogMode === 'add') {
        const h = parseInt(el.sessionHoursInput.value || '0', 10) || 0;
        const m = parseInt(el.sessionMinsInput.value || '0', 10) || 0;
        if (h > 0 || m > 0) {
            recalcStartFromDuration();
            return;
        }
    }
    updateSessionPreview();
});

el.closeSessionDialogBtn.addEventListener('click', () => closeTopLayer(el.sessionDialog));
el.cancelSessionDialogBtn.addEventListener('click', () => closeTopLayer(el.sessionDialog));

el.sessionDialogForm.addEventListener('submit', async (e) => {
    e.preventDefault();
    setSessionFormError('');

    const startIso = fromLocalDatetimeValue(el.sessionStartInput.value);
    const endLocal = el.sessionEndInput.value;
    const endIso = endLocal ? fromLocalDatetimeValue(endLocal) : null;

    if (!startIso) {
        setSessionFormError('Start time is required and must be valid.');
        return;
    }
    if (endLocal && !endIso) {
        setSessionFormError('End time is invalid.');
        return;
    }
    if (endIso && new Date(endIso).getTime() < new Date(startIso).getTime()) {
        setSessionFormError('End time must be after start time.');
        return;
    }

    el.submitSessionDialogBtn.disabled = true;
    try {
        if (sessionDialogMode === 'edit' && editingSessionIndex !== null) {
            await invoke('update_session', {
                gameId: view.gameId,
                index: editingSessionIndex,
                start: startIso,
                end: endIso,
            });
            await closeTopLayer(el.sessionDialog);
            showToast('Session updated');
        } else {
            await invoke('add_session', {
                gameId: view.gameId,
                start: startIso,
                end: endIso,
            });
            await closeTopLayer(el.sessionDialog);
            showToast('Session logged');
        }
        await loadData({ force: true });
    } catch (err) {
        setSessionFormError(String(err));
    } finally {
        el.submitSessionDialogBtn.disabled = false;
    }
});

// ==========================================================================
// Data Loading & Polling
// ==========================================================================

async function loadData({ force = false } = {}) {
    try {
        const data = await invoke('get_ui_data');
        const games = Array.isArray(data?.games) ? data.games : [];
        const allSessions = data?.sessions || {};
        const trackedIds = new Set(games.map((g) => g.id));
        const orphaned = {};
        for (const [id, list] of Object.entries(allSessions)) {
            if (!trackedIds.has(id)) {
                orphaned[id] = list;
            }
        }
        lastGames = games;
        lastSessionsMap = allSessions;
        lastState = data?.state || { active_sessions: {} };
        lastOrphaned = orphaned;
        renderActiveView({ force });
    } catch (err) {
        console.error('Failed to load tracker data:', err);
        const target = view.name === 'sessions' ? el.sessionsList : el.gameList;
        target.innerHTML = `
            <div class="empty-panel">
                <p class="empty-title">Unable to load tracking data</p>
                <p class="empty-desc">${escapeHtml(String(err))}</p>
            </div>
        `;
    }
}

async function loadRunningProcesses() {
    try {
        const list = await invoke('get_running_processes');
        runningProcesses = Array.isArray(list) ? list : [];
        if (lastGames.length === 0 && Object.keys(lastOrphaned).length === 0 && view.name === 'games') {
            renderActiveView({ force: true });
        }
        if (el.gameDialog.open && !el.execAutocompleteList.classList.contains('hidden')) {
            openCombobox();
        }
    } catch (err) {
        console.error('Failed to load running processes:', err);
    }
}

// ==========================================================================
// Static Control Wiring & Keyboard Shortcuts
// ==========================================================================

function updateSearchChrome() {
    const hasValue = searchQuery.length > 0;
    el.searchClearBtn.classList.toggle('hidden', !hasValue);
    el.searchShortcutHint.classList.toggle(
        'hidden',
        hasValue || document.activeElement === el.gameSearchInput
    );
}

const initialGameSortRadio = el.gameSortGroup.querySelector(
    `input[name="game-sort"][value="${CSS.escape(gameSort)}"]`
);
if (initialGameSortRadio) initialGameSortRadio.checked = true;

const initialSessionSortRadio = el.sessionSortGroup.querySelector(
    `input[name="session-sort"][value="${CSS.escape(sessionSort)}"]`
);
if (initialSessionSortRadio) initialSessionSortRadio.checked = true;

el.gameSearchInput.addEventListener('input', () => {
    searchQuery = el.gameSearchInput.value;
    updateSearchChrome();
    renderActiveView();
});

el.gameSearchInput.addEventListener('focus', updateSearchChrome);
el.gameSearchInput.addEventListener('blur', updateSearchChrome);

el.searchClearBtn.addEventListener('click', () => {
    searchQuery = '';
    el.gameSearchInput.value = '';
    updateSearchChrome();
    renderActiveView();
    el.gameSearchInput.focus();
});

el.gameSortGroup.addEventListener('change', (e) => {
    if (e.target instanceof HTMLInputElement && e.target.name === 'game-sort') {
        gameSort = e.target.value;
        localStorage.setItem('gtt-game-sort', gameSort);
        renderActiveView();
    }
});

el.sessionRangeGroup?.addEventListener('change', (e) => {
    if (e.target instanceof HTMLInputElement && e.target.name === 'session-range') {
        sessionRange = e.target.value;
        selectedSessionDayKey = null;
        renderActiveView({ force: true });
    }
});

el.clearDayFilterBtn?.addEventListener('click', () => {
    selectedSessionDayKey = null;
    renderActiveView({ force: true });
});

el.sessionSortGroup.addEventListener('change', (e) => {
    if (e.target instanceof HTMLInputElement && e.target.name === 'session-sort') {
        sessionSort = e.target.value;
        localStorage.setItem('gtt-session-sort', sessionSort);
        renderActiveView({ force: true });
    }
});

el.brandHomeBtn.addEventListener('click', () => {
    if (view.name !== 'games') goBackToGames();
});

el.backBtn.addEventListener('click', goBackToGames);

el.detailSectionTabs?.addEventListener('click', (e) => {
    const tabBtn = e.target.closest?.('.detail-tab');
    const tab = tabBtn?.getAttribute('data-tab');
    if (tab) setDetailTab(tab);
});

el.openAllSessionsBtn?.addEventListener('click', () => {
    setDetailTab('sessions');
});

el.headerPrimaryBtn.addEventListener('click', () => {
    if (view.name === 'sessions' && !view.orphaned) {
        openSessionDialog('add');
    } else {
        openGameDialog('add');
    }
});

el.detailArchiveGameBtn?.addEventListener('click', async () => {
    const game = lastGames.find((g) => g.id === view.gameId);
    if (game) await toggleGameArchived(game, !game.archived);
});

el.detailEditGameBtn.addEventListener('click', () => {
    const game = lastGames.find((g) => g.id === view.gameId);
    if (game) openGameDialog('edit', { game });
});

el.deleteOrphanedPageBtn.addEventListener('click', () => {
    if (view.orphaned && view.gameId) {
        handleDeleteOrphaned(view.gameId, true);
    }
});

el.copyExecBtn.addEventListener('click', async () => {
    const text = el.detailExecText.textContent || '';
    if (!text) return;
    try {
        await navigator.clipboard.writeText(text);
        showToast(`Copied ${text}`);
    } catch {
        showToast('Could not copy to clipboard', { variant: 'error' });
    }
});

el.openDataBtn.addEventListener('click', async () => {
    try {
        await invoke('open_data_folder');
    } catch (err) {
        showToast(`Could not open data folder: ${err}`, { variant: 'error' });
    }
});

// ==========================================================================
// Notification Settings Dialog
// ==========================================================================

const POSITION_LABELS = {
    'bottom-right': 'Bottom right',
    'top-right': 'Top right',
    'bottom-left': 'Bottom left',
    'top-left': 'Top left',
};

function renderStatusBarAlerts() {
    if (!el.statusbarAlertsText) return;
    if (!lastSettings.notifications_enabled) {
        el.statusbarAlertsText.textContent = 'Alerts: Off';
        return;
    }
    const posLabel = POSITION_LABELS[lastSettings.notification_position] || 'Bottom right';
    el.statusbarAlertsText.textContent = `Alerts: ${lastSettings.notification_duration_secs}s · ${posLabel}`;
}

async function loadSettingsQuietly() {
    try {
        const s = await invoke('get_settings');
        if (s) {
            lastSettings = {
                notifications_enabled: s.notifications_enabled ?? true,
                notification_duration_secs: s.notification_duration_secs ?? 5,
                notification_position: s.notification_position || 'bottom-right',
            };
        }
    } catch {
        // Keep defaults
    }
    renderStatusBarAlerts();
}

setupDialogBehavior(el.settingsDialog);

function setSettingsFormError(msg) {
    if (!msg) {
        el.settingsFormError.textContent = '';
        el.settingsFormError.classList.add('hidden');
    } else {
        el.settingsFormError.textContent = msg;
        el.settingsFormError.classList.remove('hidden');
    }
}

function getSelectedNotificationPosition() {
    const checked = el.notifyPosGrid.querySelector('input[name="notify-pos"]:checked');
    return checked ? checked.value : 'bottom-right';
}

function syncSettingsDurationUI() {
    const enabled = el.settingsNotifyToggle.checked;
    el.settingsDurationSection.classList.toggle('is-muted', !enabled);
    const secs = parseInt(el.settingsDurationInput.value || '0', 10);
    const pos = getSelectedNotificationPosition();
    el.notifyPosValue.textContent = POSITION_LABELS[pos] || 'Bottom right';
    el.inlinePreviewSecs.textContent = secs >= 1 && secs <= 60 ? `${secs}s` : '5s';

    // Populate inline preview with real most-played active game if available
    const nowSecs = Math.floor(Date.now() / 1000);
    const activePool = lastGames.filter((g) => !g.archived);
    const previewPool = activePool.length > 0 ? activePool : lastGames;
    let sample = previewPool[0] || null;
    let sampleTotal = 15120;
    if (previewPool.length > 0) {
        let best = previewPool[0];
        let bestSecs = -1;
        for (const g of previewPool) {
            const m = getGameMetrics(g, nowSecs);
            if (m.totalSecs > bestSecs) {
                bestSecs = m.totalSecs;
                best = g;
            }
        }
        sample = best;
        sampleTotal = bestSecs;
    }
    if (sample) {
        el.inlinePreviewGame.textContent = sample.name;
        const logged = sampleTotal >= 60 ? `${formatShortHours(sampleTotal)} logged` : 'First session';
        el.inlinePreviewMeta.textContent = `${logged} · ${sample.executable}`;
    } else {
        el.inlinePreviewGame.textContent = 'Elden Ring';
        el.inlinePreviewMeta.textContent = '4h 12m logged · eldenring.exe';
    }

    el.settingsDialog.querySelectorAll('.notify-preset-btn').forEach((btn) => {
        const val = parseInt(btn.getAttribute('data-secs') || '0', 10);
        btn.classList.toggle('is-selected', val === secs);
    });
}

async function openSettingsDialog() {
    setSettingsFormError('');
    await loadSettingsQuietly();
    el.settingsNotifyToggle.checked = lastSettings.notifications_enabled;
    el.settingsDurationInput.value = String(lastSettings.notification_duration_secs);
    const posRadio = el.notifyPosGrid.querySelector(
        `input[name="notify-pos"][value="${CSS.escape(lastSettings.notification_position)}"]`
    );
    if (posRadio) posRadio.checked = true;
    syncSettingsDurationUI();
    el.settingsDialog.showModal();
    el.settingsNotifyToggle.focus();
}

el.settingsBtn.addEventListener('click', openSettingsDialog);
el.statusbarAlertsBtn?.addEventListener('click', openSettingsDialog);
el.closeSettingsDialogBtn.addEventListener('click', () => closeTopLayer(el.settingsDialog));
el.cancelSettingsDialogBtn.addEventListener('click', () => closeTopLayer(el.settingsDialog));

el.settingsNotifyToggle.addEventListener('change', syncSettingsDurationUI);
el.notifyPosGrid.addEventListener('change', syncSettingsDurationUI);
el.settingsDurationInput.addEventListener('input', () => {
    setSettingsFormError('');
    syncSettingsDurationUI();
});

el.settingsDialog.querySelectorAll('.notify-preset-btn').forEach((btn) => {
    btn.addEventListener('click', () => {
        const secs = btn.getAttribute('data-secs') || '5';
        el.settingsDurationInput.value = secs;
        setSettingsFormError('');
        syncSettingsDurationUI();
    });
});

el.previewNotificationBtn.addEventListener('click', async () => {
    setSettingsFormError('');
    const secs = parseInt(el.settingsDurationInput.value || '5', 10);
    if (!Number.isInteger(secs) || secs < 1 || secs > 60) {
        setSettingsFormError('Duration must be between 1 and 60 seconds.');
        return;
    }
    const pos = getSelectedNotificationPosition();
    const theme = document.documentElement.dataset.theme || 'dark';
    try {
        await invoke('test_tracking_notification', {
            durationSecs: secs,
            position: pos,
            theme,
        });
    } catch (err) {
        setSettingsFormError(`Could not show preview: ${err}`);
    }
});

el.settingsDialogForm.addEventListener('submit', async (e) => {
    e.preventDefault();
    setSettingsFormError('');
    const enabled = el.settingsNotifyToggle.checked;
    const secs = parseInt(el.settingsDurationInput.value || '0', 10);
    const pos = getSelectedNotificationPosition();
    if (!Number.isInteger(secs) || secs < 1 || secs > 60) {
        setSettingsFormError('Duration must be between 1 and 60 seconds.');
        return;
    }

    el.submitSettingsDialogBtn.disabled = true;
    try {
        const updated = await invoke('update_settings', {
            notificationsEnabled: enabled,
            notificationDurationSecs: secs,
            notificationPosition: pos,
        });
        lastSettings = {
            notifications_enabled: updated?.notifications_enabled ?? enabled,
            notification_duration_secs: updated?.notification_duration_secs ?? secs,
            notification_position: updated?.notification_position || pos,
        };
        renderStatusBarAlerts();
        await closeTopLayer(el.settingsDialog);
        showToast(
            enabled
                ? `Tracking alerts set to ${secs}s (${POSITION_LABELS[pos] || pos})`
                : 'Tracking alerts disabled'
        );
    } catch (err) {
        setSettingsFormError(String(err));
    } finally {
        el.submitSettingsDialogBtn.disabled = false;
    }
});

el.refreshBtn.addEventListener('click', async () => {
    el.refreshBtn.classList.remove('is-spinning');
    void el.refreshBtn.offsetWidth;
    el.refreshBtn.classList.add('is-spinning');
    await Promise.all([loadData({ force: true }), loadRunningProcesses()]);
    showToast('Library refreshed', { durationMs: 2200 });
});

document.addEventListener('keydown', (e) => {
    if (isAnyModalOpen()) return;
    const tag = document.activeElement?.tagName;
    const isTyping = tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT';

    if (e.key === 'Escape') {
        if (document.activeElement === el.gameSearchInput && searchQuery) {
            searchQuery = '';
            el.gameSearchInput.value = '';
            updateSearchChrome();
            renderActiveView();
            return;
        }
        if (view.name === 'sessions') {
            goBackToGames();
        }
        return;
    }

    if (e.altKey && e.key === 'ArrowLeft' && view.name === 'sessions') {
        e.preventDefault();
        goBackToGames();
        return;
    }

    if (isTyping || e.ctrlKey || e.metaKey || e.altKey) return;

    if (e.key === '/' && view.name === 'games' && !el.libraryToolbar.classList.contains('hidden')) {
        e.preventDefault();
        el.gameSearchInput.focus();
    } else if (e.key.toLowerCase() === 'n') {
        e.preventDefault();
        if (view.name === 'sessions' && !view.orphaned) {
            openSessionDialog('add');
        } else {
            openGameDialog('add');
        }
    } else if (e.key.toLowerCase() === 'r') {
        e.preventDefault();
        el.refreshBtn.click();
    } else if (e.key === ',') {
        e.preventDefault();
        openSettingsDialog();
    } else if (e.key === '1' && view.name === 'sessions') {
        e.preventDefault();
        setDetailTab('overview');
    } else if (e.key === '2' && view.name === 'sessions') {
        e.preventDefault();
        setDetailTab('sessions');
    }
});

// ==========================================================================
// Bootstrap & Visibility-Aware Polling
// ==========================================================================

const BACKEND_POLL_MS = 2000;
const LIVE_TICK_MS = 1000;
let pollTimer = null;
let liveTickTimer = null;

function startPolling() {
    stopPolling();
    pollTimer = setInterval(() => {
        if (!isAnyModalOpen()) {
            loadData();
        }
    }, BACKEND_POLL_MS);
    liveTickTimer = setInterval(() => {
        if (!isAnyModalOpen()) {
            updateLiveTimersOnly();
        }
    }, LIVE_TICK_MS);
}

function stopPolling() {
    if (pollTimer) {
        clearInterval(pollTimer);
        pollTimer = null;
    }
    if (liveTickTimer) {
        clearInterval(liveTickTimer);
        liveTickTimer = null;
    }
}

document.addEventListener('visibilitychange', () => {
    if (document.hidden) {
        stopPolling();
    } else {
        if (!isAnyModalOpen()) loadData();
        startPolling();
    }
});

window.addEventListener('unload', stopPolling);

loadData({ force: true });
loadRunningProcesses();
loadSettingsQuietly();
startPolling();
