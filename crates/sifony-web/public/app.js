// Sifony client script: single-icon theme cycle, install tabs, copy button,
// zero-cookie telemetry beacon, login/signup flow, and admin-only dashboard.
(() => {
  'use strict';

  const THEME_KEY = 'sifony-theme';
  const VALID_THEMES = ['system', 'light', 'dark'];

  // --- Theme management (single-click cycle: system -> light -> dark) ---
  const THEME_ICONS = {
    system: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2" y="3" width="20" height="14" rx="2"/><path d="M8 21h8M12 17v4"/></svg>',
    light: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41"/></svg>',
    dark: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/></svg>',
  };

  let currentTheme = 'system';

  const pendingMediaListeners = new WeakMap();

  function syncThemeMedia(chosen) {
    const prefersDark = window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches;
    const effective = chosen === 'system' ? (prefersDark ? 'dark' : 'light') : chosen;
    document.querySelectorAll('video[data-theme-video]').forEach((video) => {
      const targetPoster = effective === 'light' ? video.dataset.posterLight : video.dataset.posterDark;
      if (targetPoster && video.getAttribute('poster') !== targetPoster) {
        video.setAttribute('poster', targetPoster);
      }
      const target = effective === 'light' ? video.dataset.srcLight : video.dataset.srcDark;
      if (!target || video.getAttribute('src') === target) return;
      const prev = pendingMediaListeners.get(video);
      if (prev) {
        video.removeEventListener('loadedmetadata', prev.handler);
      }
      const resumeAt = prev ? prev.resumeAt : (video.currentTime || 0);
      const wasPlaying = prev ? prev.wasPlaying : !video.paused;
      const onLoaded = () => {
        pendingMediaListeners.delete(video);
        if (resumeAt > 0 && resumeAt < (video.duration || 0)) video.currentTime = resumeAt;
        if (wasPlaying) video.play().catch(() => {});
      };
      pendingMediaListeners.set(video, { handler: onLoaded, resumeAt, wasPlaying });
      video.addEventListener('loadedmetadata', onLoaded, { once: true });
      video.setAttribute('src', target);
      video.load();
    });
  }

  function applyTheme(theme) {
    const chosen = VALID_THEMES.includes(theme) ? theme : 'system';
    currentTheme = chosen;
    if (chosen === 'system') {
      document.documentElement.removeAttribute('data-theme');
    } else {
      document.documentElement.setAttribute('data-theme', chosen);
    }
    try {
      localStorage.setItem(THEME_KEY, chosen);
    } catch (_) {
      // Ignore storage errors.
    }
    const toggle = document.getElementById('theme-toggle');
    if (toggle) {
      const next = VALID_THEMES[(VALID_THEMES.indexOf(chosen) + 1) % VALID_THEMES.length];
      const label = `Theme: ${chosen} (click for ${next})`;
      toggle.setAttribute('aria-label', label);
      toggle.setAttribute('title', label);
      toggle.innerHTML = THEME_ICONS[chosen];
    }
    syncThemeMedia(chosen);
  }

  function initTheme() {
    let saved = 'system';
    try {
      saved = localStorage.getItem(THEME_KEY) || 'system';
    } catch (_) {
      saved = 'system';
    }
    applyTheme(saved);
    if (window.matchMedia) {
      const mq = window.matchMedia('(prefers-color-scheme: dark)');
      if (mq.addEventListener) {
        mq.addEventListener('change', () => {
          if (currentTheme === 'system') syncThemeMedia('system');
        });
      }
    }
    const toggle = document.getElementById('theme-toggle');
    if (toggle) {
      toggle.addEventListener('click', () => {
        const next = VALID_THEMES[(VALID_THEMES.indexOf(currentTheme) + 1) % VALID_THEMES.length];
        applyTheme(next);
      });
    }
  }

  // --- Privacy-first zero-cookie telemetry beacon ---
  function isLocalHost() {
    return /^(localhost|127\.0\.0\.1|\[::1\])$/.test(location.hostname);
  }

  function canSendBeacon() {
    const dnt = navigator.doNotTrack === '1' || window.doNotTrack === '1';
    const gpc = navigator.globalPrivacyControl === true;
    return !dnt && !gpc && !isLocalHost();
  }

  function sendEvent(event, errorType = '') {
    if (!canSendBeacon()) return;
    const payload = JSON.stringify({
      component: 'web',
      version: '0.1.4',
      os: 'web',
      event,
      error_type: errorType,
      count: 1,
    });
    try {
      if (navigator.sendBeacon) {
        navigator.sendBeacon('/api/event', new Blob([payload], { type: 'application/json' }));
        return;
      }
      fetch('/api/event', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: payload,
        keepalive: true,
      }).catch(() => {});
    } catch (_) {
      // Fail open.
    }
  }

  // --- Install command tabs & copy button ---
  const INSTALL_CMDS = {
    script: 'curl -fsSL https://raw.githubusercontent.com/oldtechnologies/sifony/master/install.sh | bash',
    brew: 'brew install oldtechnologies/tap/sifony',
    uv: 'uv tool install sifony',
    pip: 'pip install sifony',
    cargo: 'cargo install sifony-cli',
  };

  const COPY_ICON = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="13" height="13" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>';
  const COPIED_ICON = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6 9 17l-5-5"/></svg>';

  function wireCopyButton(btn, getText, eventName) {
    btn.innerHTML = COPY_ICON;
    btn.setAttribute('aria-label', 'Copy command');
    btn.setAttribute('title', 'Copy');
    btn.addEventListener('click', async () => {
      try {
        await navigator.clipboard.writeText(getText());
        btn.innerHTML = COPIED_ICON;
        btn.classList.add('is-copied');
        btn.setAttribute('aria-label', 'Copied');
        btn.setAttribute('title', 'Copied');
        if (eventName) sendEvent(eventName);
        setTimeout(() => {
          btn.innerHTML = COPY_ICON;
          btn.classList.remove('is-copied');
          btn.setAttribute('aria-label', 'Copy command');
          btn.setAttribute('title', 'Copy');
        }, 1500);
      } catch (_) {
        btn.setAttribute('title', 'Select and copy');
      }
    });
  }

  function initInstallTabs() {
    const cmdEl = document.getElementById('install-cmd');
    const copyBtn = document.getElementById('copy-install-btn');
    const tabs = document.querySelectorAll('.tab-btn[data-install]');
    if (cmdEl && tabs.length) {
      tabs.forEach((tab) => {
        tab.addEventListener('click', () => {
          const key = tab.dataset.install;
          cmdEl.textContent = INSTALL_CMDS[key] || INSTALL_CMDS.script;
          tabs.forEach((t) => t.setAttribute('aria-selected', t === tab ? 'true' : 'false'));
        });
      });
    }
    if (copyBtn && cmdEl) {
      wireCopyButton(copyBtn, () => cmdEl.textContent, 'copy_install');
    }

    // Add copy icon buttons to every terminal/code block across all pages.
    document.querySelectorAll('.code-block').forEach((block) => {
      if (block.querySelector('.copy-btn')) return;
      const code = block.querySelector('code');
      if (!code) return;
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'copy-btn';
      wireCopyButton(btn, () => code.textContent, 'copy_install');
      block.appendChild(btn);
    });
  }

  // --- Safe internal redirect helper (returns literal strings only to satisfy CodeQL) ---
  function safeNextPath(raw) {
    switch (raw) {
      case '/':
        return '/';
      case '/profile.html':
        return '/profile.html';
      case '/dashboard.html':
        return '/dashboard.html';
      case '/docs.html':
        return '/docs.html';
      case '/support.html':
        return '/support.html';
      case '/privacy.html':
        return '/privacy.html';
      case '/terms.html':
        return '/terms.html';
      default:
        return '';
    }
  }

  // --- Shared current-user fetch (fail-open on static localhost) ---
  let cachedUserPromise = null;
  function fetchCurrentUser() {
    if (!cachedUserPromise) {
      cachedUserPromise = fetch('/api/auth/me', { credentials: 'same-origin' })
        .then((res) => (res.ok ? res.json() : null))
        .then((body) => (body && body.ok && body.user ? body.user : null))
        .catch(() => null);
    }
    return cachedUserPromise;
  }

  function updateHeaderAuthState() {
    const btn = document.getElementById('nav-profile-btn');
    if (!btn) return;
    fetchCurrentUser().then((user) => {
      if (!user) return;
      btn.href = '/profile.html';
      const label = `Profile (@${user.username || user.email})`;
      btn.setAttribute('aria-label', label);
      btn.title = label;
    });
  }

  // --- Auth page (Login: username+password | Signup: full_name+username+email+password) ---
  function initAuthPage() {
    const form = document.getElementById('auth-form');
    if (!form) return;

    // Redirect already-authenticated users away from /auth.html.
    const params = new URLSearchParams(location.search);
    const nextPath = safeNextPath(params.get('next'));
    fetchCurrentUser().then((user) => {
      if (!user) return;
      location.href = nextPath || (user.role === 'admin' ? '/dashboard.html' : '/profile.html');
    });

    let mode = params.get('mode') === 'signup' ? 'signup' : 'login';
    const tabs = document.querySelectorAll('.tab-btn[data-auth-mode]');
    const titleEl = document.getElementById('auth-title');
    const subEl = document.getElementById('auth-sub');
    const submitEl = document.getElementById('auth-submit');
    const msgEl = document.getElementById('auth-msg');
    const fullNameField = document.getElementById('field-full-name');
    const emailField = document.getElementById('field-email');
    const fullNameEl = document.getElementById('auth-full-name');
    const usernameEl = document.getElementById('auth-username');
    const emailEl = document.getElementById('auth-email');
    const pwEl = document.getElementById('auth-password');

    function setMsg(text, isOk) {
      if (!msgEl) return;
      msgEl.textContent = text;
      msgEl.className = `form-msg ${isOk ? 'is-ok' : 'is-error'}`;
    }

    function setMode(next) {
      mode = next === 'signup' ? 'signup' : 'login';
      const isSignup = mode === 'signup';
      tabs.forEach((t) => t.setAttribute('aria-selected', t.dataset.authMode === mode ? 'true' : 'false'));
      if (fullNameField) fullNameField.hidden = !isSignup;
      if (emailField) emailField.hidden = !isSignup;
      if (fullNameEl) fullNameEl.required = isSignup;
      if (emailEl) emailEl.required = isSignup;
      if (titleEl) titleEl.textContent = isSignup ? 'Create account' : 'Sign in';
      if (subEl) {
        subEl.textContent = isSignup
          ? 'Create a Sifony account with your details below.'
          : 'Sign in with your username and password.';
      }
      if (submitEl) submitEl.textContent = isSignup ? 'Create Account' : 'Sign In';
      if (pwEl) pwEl.setAttribute('autocomplete', isSignup ? 'new-password' : 'current-password');
      if (msgEl) msgEl.className = 'form-msg';
    }

    const pwHint = document.getElementById('pw-hint');

    function updatePasswordHint(force) {
      if (!pwEl || !pwHint) return;
      const val = pwEl.value || '';
      if (!val && !force) {
        pwHint.textContent = '';
        pwHint.className = 'field-hint';
        return;
      }
      if (mode === 'signup') {
        if (val.length < 6) {
          pwHint.textContent = '✕ At least 6 characters required';
          pwHint.className = 'field-hint is-err';
        } else if (val.length > 18) {
          pwHint.textContent = '✕ Maximum 18 characters';
          pwHint.className = 'field-hint is-err';
        } else if (!/^[A-Za-z0-9!@#$*_-]+$/.test(val)) {
          pwHint.textContent = '✕ Only letters, numbers & !@#$*_- allowed';
          pwHint.className = 'field-hint is-err';
        } else if (!/[A-Za-z]/.test(val) || !/\d/.test(val)) {
          pwHint.textContent = '✕ Include both letters and numbers';
          pwHint.className = 'field-hint is-err';
        } else {
          pwHint.textContent = '✓ Looks good';
          pwHint.className = 'field-hint is-ok';
        }
      } else {
        if (!val) {
          pwHint.textContent = '✕ Password is required';
          pwHint.className = 'field-hint is-err';
        } else {
          pwHint.textContent = '✓ Ready';
          pwHint.className = 'field-hint is-ok';
        }
      }
    }

    if (pwEl) {
      pwEl.addEventListener('blur', () => updatePasswordHint(true));
      pwEl.addEventListener('input', () => updatePasswordHint(false));
    }

    tabs.forEach((t) => t.addEventListener('click', () => {
      setMode(t.dataset.authMode);
      if (pwHint) {
        pwHint.textContent = '';
        pwHint.className = 'field-hint';
      }
    }));
    setMode(mode);

    const OAUTH_ERRORS = {
      google_not_configured: 'Google sign-in is not configured yet (add GOOGLE_CLIENT_ID and GOOGLE_CLIENT_SECRET in Cloudflare).',
      github_not_configured: 'GitHub sign-in is not configured yet (add GITHUB_CLIENT_ID and GITHUB_CLIENT_SECRET in Cloudflare).',
      oauth_state_invalid: 'Sign-in session expired. Please try again.',
      google_token_failed: 'Could not complete Google sign-in. Please try again.',
      github_token_failed: 'Could not complete GitHub sign-in. Please try again.',
      google_profile_failed: 'Could not read your Google profile.',
      github_profile_failed: 'Could not read your GitHub profile.',
      google_email_missing: 'Your Google account did not share an email address.',
      google_email_unverified: 'Please verify your Google email address before signing in.',
      google_already_linked: 'That Google account is already linked to another Sifony account.',
      github_already_linked: 'That GitHub account is already linked to another Sifony account.',
    };
    const errParam = params.get('error');
    if (errParam && OAUTH_ERRORS[errParam]) {
      setMsg(OAUTH_ERRORS[errParam], false);
    }

    const RESERVED_USERNAMES = new Set(['admin', 'user', 'sifony', 'developer', 'root', 'support', 'system', 'api', 'security']);
    const ERR_LABELS = {
      invalid_full_name: 'Full name must be 2–80 characters.',
      invalid_username: 'Username must be 4–8 alphanumeric characters (letters & numbers only).',
      username_reserved: 'That username is reserved. Please choose another.',
      invalid_email: 'Please enter a valid email address.',
      disposable_email: 'Temporary/disposable email addresses are not allowed.',
      password_too_short: 'Password must be at least 6 characters.',
      password_too_long: 'Password must be 18 characters or fewer.',
      password_too_weak: 'Password must contain at least one letter and one number.',
      password_invalid_char: 'Password may only use letters, numbers, and !@#$*_-.',
      account_already_exists: 'An account with that username or email already exists.',
      invalid_credentials: 'Incorrect username or password.',
    };

    form.addEventListener('submit', async (e) => {
      e.preventDefault();
      const username = (usernameEl ? usernameEl.value : '').trim();
      const password = pwEl ? pwEl.value : '';
      let payload;
      if (mode === 'signup') {
        const full_name = (fullNameEl ? fullNameEl.value : '').trim();
        const email = (emailEl ? emailEl.value : '').trim();
        if (full_name.length < 2) {
          setMsg(ERR_LABELS.invalid_full_name, false);
          return;
        }
        if (RESERVED_USERNAMES.has(username.toLowerCase())) {
          setMsg(ERR_LABELS.username_reserved, false);
          return;
        }
        if (!/^[A-Za-z0-9]{4,8}$/.test(username)) {
          setMsg(ERR_LABELS.invalid_username, false);
          return;
        }
        if (!email.includes('@')) {
          setMsg(ERR_LABELS.invalid_email, false);
          return;
        }
        if (password.length < 6) {
          setMsg(ERR_LABELS.password_too_short, false);
          return;
        }
        if (password.length > 18) {
          setMsg(ERR_LABELS.password_too_long, false);
          return;
        }
        if (!/^[A-Za-z0-9!@#$*_-]+$/.test(password)) {
          setMsg(ERR_LABELS.password_invalid_char, false);
          return;
        }
        if (!/[A-Za-z]/.test(password) || !/\d/.test(password)) {
          setMsg(ERR_LABELS.password_too_weak, false);
          return;
        }
        payload = { full_name, username, email, password };
      } else {
        if (!username || !password) {
          setMsg('Enter your username and password.', false);
          return;
        }
        payload = { username, password };
      }

      if (submitEl) submitEl.disabled = true;
      try {
        const res = await fetch(`/api/auth/${mode}`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          credentials: 'same-origin',
          body: JSON.stringify(payload),
        });
        const body = await res.json().catch(() => ({}));
        if (!res.ok || !body.ok) {
          setMsg(ERR_LABELS[body.error] || `Authentication failed (${res.status}).`, false);
          return;
        }
        const role = body.user && body.user.role;
        location.href = nextPath || (role === 'admin' ? '/dashboard.html' : '/profile.html');
      } catch (_) {
        setMsg('Auth API is only active on the Cloudflare Worker deployment (not static localhost).', false);
      } finally {
        if (submitEl) submitEl.disabled = false;
      }
    });
  }

  // --- Profile page (for all signed-in users) ---
  function initProfilePage() {
    const content = document.getElementById('profile-content');
    const gate = document.getElementById('profile-gate');
    if (!content) return;

    const setText = (id, v) => {
      const el = document.getElementById(id);
      if (el) el.textContent = v;
    };

    const form = document.getElementById('profile-form');
    const editName = document.getElementById('edit-full-name');
    const editUsername = document.getElementById('edit-username');
    const usernameHint = document.getElementById('username-edit-hint');
    const emailInput = document.getElementById('prof-email-input');
    const profMsg = document.getElementById('profile-msg');
    const pwForm = document.getElementById('password-form');
    const pwMsg = document.getElementById('password-msg');
    const googleBtn = document.getElementById('google-connect-btn');
    const googleStatus = document.getElementById('google-status-text');
    const githubBtn = document.getElementById('github-connect-btn');
    const githubStatus = document.getElementById('github-status-text');
    const adminLink = document.getElementById('admin-dash-link');
    const logoutBtn = document.getElementById('profile-logout-btn');

    function typeLabel(role) {
      if (role === 'admin') return 'Admin';
      if (role === 'dev') return 'Dev';
      return 'User';
    }

    function initialsOf(name) {
      const parts = String(name || 'S').trim().split(/\s+/).filter(Boolean);
      return parts.slice(0, 2).map((p) => p[0].toUpperCase()).join('') || 'S';
    }

    function showUser(u) {
      if (gate) gate.hidden = true;
      content.hidden = false;
      setText('prof-full-name', u.full_name || '-');
      setText('prof-username-header', u.username ? `@${u.username}` : '-');
      setText('prof-type', u.type || typeLabel(u.role));
      setText('prof-avatar', initialsOf(u.full_name || u.username));
      if (editName) editName.value = u.full_name || '';
      if (emailInput) emailInput.value = u.email || '';
      if (editUsername) {
        editUsername.value = u.username || '';
        editUsername.disabled = Boolean(u.username_changed);
      }
      if (usernameHint) {
        if (u.username_changed) {
          usernameHint.textContent = 'Username already changed once (locked).';
          usernameHint.className = 'field-hint';
        } else {
          usernameHint.textContent = '4-8 alphanumeric chars. You can change this once.';
          usernameHint.className = 'field-hint';
        }
      }
      const emailBadge = document.getElementById('email-verified-badge');
      const otpBox = document.getElementById('otp-verify-box');
      if (emailBadge) emailBadge.hidden = !u.email_verified;
      if (otpBox) otpBox.hidden = Boolean(u.email_verified);
      if (adminLink) {
        adminLink.hidden = u.role !== 'admin';
        adminLink.href = '/dashboard.html';
      }
      const pwCurrentField = document.getElementById('pw-current-field');
      const pwCurrentInput = document.getElementById('pw-current');
      const pwHeading = document.getElementById('pw-heading');
      const pwSubmitBtn = document.getElementById('pw-submit-btn');
      const needsCurrent = u.has_password !== false;
      if (pwCurrentField) pwCurrentField.hidden = !needsCurrent;
      if (pwCurrentInput) pwCurrentInput.required = needsCurrent;
      if (pwHeading) pwHeading.textContent = needsCurrent ? 'Change Password' : 'Set Password';
      if (pwSubmitBtn) pwSubmitBtn.textContent = needsCurrent ? 'Update Password' : 'Set Password';
      function wireProviderBtn(btn, statusEl, connected, label, provider) {
        if (statusEl) statusEl.textContent = connected ? label : 'Not connected';
        if (!btn) return;
        btn.onclick = null;
        if (connected) {
          btn.textContent = 'Disconnect';
          btn.classList.add('btn-solid');
          btn.href = '#';
          btn.onclick = async (e) => {
            e.preventDefault();
            const res = await fetch('/api/auth/disconnect', {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              credentials: 'same-origin',
              body: JSON.stringify({ provider }),
            }).catch(() => null);
            const body = res ? await res.json().catch(() => null) : null;
            if (res && res.ok && body && body.user) showUser(body.user);
          };
        } else {
          btn.textContent = 'Connect';
          btn.classList.remove('btn-solid');
          btn.href = `/api/auth/${provider}/start`;
        }
      }
      wireProviderBtn(googleBtn, googleStatus, u.google_connected, u.google_email || 'Connected', 'google');
      wireProviderBtn(githubBtn, githubStatus, u.github_connected, u.github_login ? `@${u.github_login}` : 'Connected', 'github');
      const oauthMsg = document.getElementById('oauth-connect-msg');
      const oauthErr = new URLSearchParams(window.location.search).get('error');
      const PROFILE_OAUTH_ERRORS = {
        google_already_linked: 'That Google account is already linked to another Sifony account.',
        github_already_linked: 'That GitHub account is already linked to another Sifony account.',
        oauth_state_invalid: 'Connection session expired. Please try again.',
        google_not_configured: 'Google sign-in is not configured in Cloudflare.',
        github_not_configured: 'GitHub sign-in is not configured in Cloudflare.',
        google_token_failed: 'Could not complete Google connection. Please try again.',
        github_token_failed: 'Could not complete GitHub connection. Please try again.',
        google_profile_failed: 'Could not read your Google profile.',
        github_profile_failed: 'Could not read your GitHub profile.',
        google_email_missing: 'Your Google account did not share an email address.',
        google_email_unverified: 'Please verify your Google email address before connecting.',
      };
      if (oauthMsg && oauthErr && PROFILE_OAUTH_ERRORS[oauthErr]) {
        oauthMsg.textContent = PROFILE_OAUTH_ERRORS[oauthErr];
        oauthMsg.className = 'form-msg is-error';
      }
    }

    const sessionsList = document.getElementById('sessions-list');
    const revokeOthersBtn = document.getElementById('revoke-others-btn');
    const sessionsMsg = document.getElementById('sessions-msg');
    const deleteBtn = document.getElementById('delete-account-btn');
    const dangerMsg = document.getElementById('danger-msg');

    function renderSessions(items) {
      if (!sessionsList) return;
      sessionsList.textContent = '';
      if (!items || !items.length) {
        const p = document.createElement('p');
        p.className = 'session-meta';
        p.textContent = 'No active sessions found.';
        sessionsList.appendChild(p);
        return;
      }
      for (const s of items) {
        const row = document.createElement('div');
        row.className = 'profile-row';
        const info = document.createElement('div');
        info.style.flex = '1';
        const title = document.createElement('div');
        title.className = 'profile-val';
        title.textContent = s.is_current ? 'Current session' : `Session ${s.id_prefix}`;
        const meta = document.createElement('div');
        meta.className = 'session-meta';
        const created = new Date((s.created_at || 0) * 1000).toLocaleDateString();
        meta.textContent = `Signed in ${created}`;
        info.append(title, meta);
        row.appendChild(info);

        if (s.is_current) {
          const btn = document.createElement('button');
          btn.type = 'button';
          btn.className = 'btn';
          btn.textContent = 'Active';
          btn.disabled = true;
          row.appendChild(btn);
        } else {
          const btn = document.createElement('button');
          btn.type = 'button';
          btn.className = 'btn';
          btn.textContent = 'Revoke';
          btn.addEventListener('click', async () => {
            await fetch('/api/auth/sessions/revoke', {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              credentials: 'same-origin',
              body: JSON.stringify({ id_prefix: s.id_prefix }),
            }).catch(() => {});
            loadSessions();
          });
          row.appendChild(btn);
        }
        sessionsList.appendChild(row);
      }
    }

    function loadSessions() {
      fetch('/api/auth/sessions', { credentials: 'same-origin' })
        .then((r) => (r.ok ? r.json() : null))
        .then((body) => renderSessions(body && body.sessions ? body.sessions : []))
        .catch(() => renderSessions([]));
    }

    fetchCurrentUser()
      .then((user) => {
        if (user) {
          showUser(user);
          loadSessions();
        } else {
          if (gate) gate.hidden = false;
          content.hidden = true;
        }
      });

    if (revokeOthersBtn) {
      revokeOthersBtn.addEventListener('click', async () => {
        const res = await fetch('/api/auth/sessions/revoke', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          credentials: 'same-origin',
          body: JSON.stringify({ others: true }),
        }).catch(() => null);
        if (sessionsMsg) {
          sessionsMsg.textContent = res && res.ok ? 'All other sessions signed out.' : 'Could not revoke sessions.';
          sessionsMsg.className = `form-msg ${res && res.ok ? 'is-ok' : 'is-error'}`;
        }
        loadSessions();
      });
    }

    if (deleteBtn) {
      deleteBtn.addEventListener('click', async () => {
        const confirmText = window.prompt('Type DELETE to permanently remove your account and all sessions:');
        if (confirmText !== 'DELETE') return;
        const res = await fetch('/api/auth/delete', {
          method: 'POST',
          credentials: 'same-origin',
        }).catch(() => null);
        if (res && res.ok) {
          location.href = '/';
        } else if (dangerMsg) {
          dangerMsg.textContent = 'Could not delete account.';
          dangerMsg.className = 'form-msg is-error';
        }
      });
    }

    const PROFILE_ERRORS = {
      invalid_full_name: 'Full name must be 2-80 characters.',
      invalid_username: 'Username must be 4-8 alphanumeric characters.',
      username_reserved: 'That username is reserved.',
      username_already_changed: 'Username can only be changed once in a lifetime.',
      username_taken: 'That username is already taken.',
    };

    if (form) {
      form.addEventListener('submit', async (e) => {
        e.preventDefault();
        const full_name = (editName ? editName.value : '').trim();
        const payload = { full_name };
        if (editUsername && !editUsername.disabled && editUsername.value.trim()) {
          payload.username = editUsername.value.trim();
        }
        try {
          const res = await fetch('/api/auth/profile', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            credentials: 'same-origin',
            body: JSON.stringify(payload),
          });
          const body = await res.json().catch(() => ({}));
          if (!res.ok || !body.ok) {
            if (profMsg) {
              profMsg.textContent = PROFILE_ERRORS[body.error] || 'Could not update profile.';
              profMsg.className = 'form-msg is-error';
            }
            return;
          }
          showUser(body.user);
          if (profMsg) {
            profMsg.textContent = 'Profile updated.';
            profMsg.className = 'form-msg is-ok';
          }
        } catch (_) {
          if (profMsg) {
            profMsg.textContent = 'Profile updates require the Cloudflare Worker deployment.';
            profMsg.className = 'form-msg is-error';
          }
        }
      });
    }

    if (pwForm) {
      pwForm.addEventListener('submit', async (e) => {
        e.preventDefault();
        const current_password = document.getElementById('pw-current')?.value || '';
        const new_password = document.getElementById('pw-new')?.value || '';
        const confirm = document.getElementById('pw-confirm')?.value || '';
        if (new_password !== confirm) {
          if (pwMsg) {
            pwMsg.textContent = 'New passwords do not match.';
            pwMsg.className = 'form-msg is-error';
          }
          return;
        }
        if (new_password.length < 6 || new_password.length > 18 || !/^[A-Za-z0-9!@#$*_-]+$/.test(new_password) || !/[A-Za-z]/.test(new_password) || !/\d/.test(new_password)) {
          if (pwMsg) {
            pwMsg.textContent = 'Password must be 6-18 chars with letters, numbers, and only !@#$*_-.';
            pwMsg.className = 'form-msg is-error';
          }
          return;
        }
        try {
          const res = await fetch('/api/auth/password', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            credentials: 'same-origin',
            body: JSON.stringify({ current_password, new_password }),
          });
          const body = await res.json().catch(() => ({}));
          if (!res.ok || !body.ok) {
            if (pwMsg) {
              pwMsg.textContent = body.error === 'current_password_incorrect'
                ? 'Current password is incorrect.'
                : 'Could not update password.';
              pwMsg.className = 'form-msg is-error';
            }
            return;
          }
          pwForm.reset();
          const cf = document.getElementById('pw-current-field');
          const ci = document.getElementById('pw-current');
          const ch = document.getElementById('pw-heading');
          const cb = document.getElementById('pw-submit-btn');
          if (cf) cf.hidden = false;
          if (ci) ci.required = true;
          if (ch) ch.textContent = 'Change Password';
          if (cb) cb.textContent = 'Update Password';
          if (pwMsg) {
            pwMsg.textContent = 'Password updated.';
            pwMsg.className = 'form-msg is-ok';
          }
        } catch (_) {
          if (pwMsg) {
            pwMsg.textContent = 'Password updates require the Cloudflare Worker deployment.';
            pwMsg.className = 'form-msg is-error';
          }
        }
      });
    }

    const otpSendBtn = document.getElementById('otp-send-btn');
    const otpVerifyBtn = document.getElementById('otp-verify-btn');
    const otpCodeInput = document.getElementById('otp-code-input');
    const otpMsg = document.getElementById('otp-msg');

    if (otpSendBtn) {
      otpSendBtn.addEventListener('click', async () => {
        otpSendBtn.disabled = true;
        try {
          const res = await fetch('/api/auth/otp/send', { method: 'POST', credentials: 'same-origin' });
          const body = await res.json().catch(() => ({}));
          if (otpMsg) {
            otpMsg.textContent = res.ok && body.ok
              ? 'Verification code sent. Check your inbox (expires in 10 min).'
              : (body.error === 'brevo_not_configured'
                ? 'Email OTP not configured yet (add BREVO_API_KEY and BREVO_SENDER_EMAIL in Cloudflare).'
                : `Could not send code (${body.error || res.status}).`);
            otpMsg.className = `form-msg ${res.ok && body.ok ? 'is-ok' : 'is-error'}`;
          }
        } catch (_) {
          if (otpMsg) {
            otpMsg.textContent = 'Could not reach OTP endpoint.';
            otpMsg.className = 'form-msg is-error';
          }
        } finally {
          otpSendBtn.disabled = false;
        }
      });
    }

    if (otpVerifyBtn && otpCodeInput) {
      otpVerifyBtn.addEventListener('click', async () => {
        const code = otpCodeInput.value.trim();
        if (!/^\d{6}$/.test(code)) {
          if (otpMsg) {
            otpMsg.textContent = 'Enter a valid 6-digit code.';
            otpMsg.className = 'form-msg is-error';
          }
          return;
        }
        otpVerifyBtn.disabled = true;
        try {
          const res = await fetch('/api/auth/otp/verify', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            credentials: 'same-origin',
            body: JSON.stringify({ code }),
          });
          const body = await res.json().catch(() => ({}));
          if (!res.ok || !body.ok) {
            const msgs = {
              otp_expired: 'Code expired. Click Send Code for a new one.',
              otp_locked: 'Too many wrong attempts. Request a new code.',
              otp_incorrect: 'Incorrect code. Please try again.',
              otp_missing: 'Click Send Code first.',
            };
            if (otpMsg) {
              otpMsg.textContent = msgs[body.error] || 'Verification failed.';
              otpMsg.className = 'form-msg is-error';
            }
            return;
          }
          if (body.user) showUser(body.user);
        } catch (_) {
          if (otpMsg) {
            otpMsg.textContent = 'Could not reach verification endpoint.';
            otpMsg.className = 'form-msg is-error';
          }
        } finally {
          otpVerifyBtn.disabled = false;
        }
      });
    }

    if (logoutBtn) {
      logoutBtn.addEventListener('click', async () => {
        await fetch('/api/auth/logout', { method: 'POST', credentials: 'same-origin' }).catch(() => {});
        location.href = '/';
      });
    }
  }

  // --- Admin-only Dashboard ---
  function renderBars(container, obj, isErr) {
    if (!container) return;
    container.textContent = '';
    const entries = Object.entries(obj || {}).sort((a, b) => b[1] - a[1]);
    if (!entries.length) {
      const p = document.createElement('p');
      p.textContent = 'No data recorded for this window yet.';
      p.style.color = 'var(--text-muted)';
      container.appendChild(p);
      return;
    }
    const max = Math.max(1, ...entries.map(([, v]) => Number(v) || 0));
    const total = entries.reduce((sum, [, v]) => sum + (Number(v) || 0), 0) || 1;
    for (const [label, count] of entries) {
      const num = Number(count) || 0;
      const pctShare = Math.round((num / total) * 100);
      const row = document.createElement('div');
      row.className = 'bar-row';

      const meta = document.createElement('div');
      meta.className = 'bar-meta';

      const nameEl = document.createElement('span');
      nameEl.className = 'bar-label';
      nameEl.textContent = label;

      const countEl = document.createElement('span');
      countEl.className = 'bar-count';
      countEl.textContent = `${num.toLocaleString()} (${pctShare}%)`;

      meta.append(nameEl, countEl);

      const track = document.createElement('div');
      track.className = 'bar-track';

      const fill = document.createElement('div');
      fill.className = isErr ? 'bar-fill err' : 'bar-fill';
      fill.style.width = `${Math.max(2, Math.round((num / max) * 100))}%`;
      track.appendChild(fill);

      row.append(meta, track);
      container.appendChild(row);
    }
  }

  function svgEl(tag, attrs = {}) {
    const el = document.createElementNS('http://www.w3.org/2000/svg', tag);
    for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, String(v));
    return el;
  }

  function renderLineChart(container, dailyObj, options = {}) {
    if (!container) return;
    container.textContent = '';
    const entries = Object.entries(dailyObj || {}).sort((a, b) => a[0].localeCompare(b[0]));
    if (!entries.length) {
      const p = document.createElement('p');
      p.textContent = 'No daily data yet.';
      p.style.color = 'var(--text-muted)';
      container.appendChild(p);
      return;
    }

    const isErr = Boolean(options.isErr);
    const unit = options.unit || 'events';
    const W = 760;
    const H = 240;
    const padL = 44;
    const padR = 18;
    const padT = 24;
    const padB = 34;
    const plotW = W - padL - padR;
    const plotH = H - padT - padB;
    const maxVal = Math.max(1, ...entries.map(([, v]) => Number(v) || 0));

    const svg = svgEl('svg', { viewBox: `0 0 ${W} ${H}`, class: 'line-svg', role: 'img' });
    const tooltip = document.createElement('div');
    tooltip.className = 'chart-tooltip';

    [0, 0.5, 1].forEach((f) => {
      const y = padT + plotH * (1 - f);
      svg.appendChild(svgEl('line', { x1: padL, y1: y, x2: W - padR, y2: y, class: 'grid-line' }));
      const lbl = svgEl('text', { x: padL - 10, y: y + 4, 'text-anchor': 'end', class: 'axis-label' });
      lbl.textContent = Math.round(maxVal * f).toLocaleString();
      svg.appendChild(lbl);
    });

    const pts = entries.map(([day, count], i) => {
      const x = entries.length === 1 ? padL + plotW / 2 : padL + (i / (entries.length - 1)) * plotW;
      const y = padT + plotH * (1 - (Number(count) || 0) / maxVal);
      return { x, y, day, count: Number(count) || 0 };
    });

    const lineD = pts.map((p, i) => `${i === 0 ? 'M' : 'L'}${p.x.toFixed(1)},${p.y.toFixed(1)}`).join(' ');
    const areaD = `${lineD} L${pts[pts.length - 1].x.toFixed(1)},${(padT + plotH).toFixed(1)} L${pts[0].x.toFixed(1)},${(padT + plotH).toFixed(1)} Z`;

    svg.appendChild(svgEl('path', { d: areaD, class: isErr ? 'area-path err' : 'area-path' }));
    svg.appendChild(svgEl('path', { d: lineD, class: isErr ? 'line-path err' : 'line-path' }));

    const crosshair = svgEl('line', {
      x1: padL, y1: padT, x2: padL, y2: padT + plotH, class: 'crosshair',
    });
    svg.appendChild(crosshair);

    const step = Math.max(1, Math.ceil(entries.length / 7));
    const dots = pts.map((p, i) => {
      const dot = svgEl('circle', {
        cx: p.x.toFixed(1),
        cy: p.y.toFixed(1),
        r: 3.5,
        class: isErr ? 'line-dot err' : 'line-dot',
      });
      svg.appendChild(dot);

      if (i % step === 0 || i === pts.length - 1) {
        const xl = svgEl('text', { x: p.x.toFixed(1), y: H - 8, 'text-anchor': 'middle', class: 'axis-label' });
        xl.textContent = p.day.slice(5);
        svg.appendChild(xl);
      }
      return dot;
    });

    let activeIdx = -1;
    function showNearest(clientX) {
      const rect = svg.getBoundingClientRect();
      if (!rect.width) return;
      const svgX = ((clientX - rect.left) / rect.width) * W;
      let best = 0;
      let bestDist = Infinity;
      for (let i = 0; i < pts.length; i++) {
        const d = Math.abs(pts[i].x - svgX);
        if (d < bestDist) {
          bestDist = d;
          best = i;
        }
      }
      if (best !== activeIdx) {
        if (activeIdx >= 0) dots[activeIdx].classList.remove('active');
        dots[best].classList.add('active');
        activeIdx = best;
      }
      const p = pts[best];
      crosshair.setAttribute('x1', p.x.toFixed(1));
      crosshair.setAttribute('x2', p.x.toFixed(1));
      crosshair.classList.add('is-visible');
      tooltip.textContent = `${p.day}: ${p.count.toLocaleString()} ${unit}`;
      const pctX = Math.max(10, Math.min(90, (p.x / W) * 100));
      tooltip.style.left = `${pctX}%`;
      tooltip.style.top = `${(p.y / H) * 100}%`;
      tooltip.classList.add('is-visible');
    }

    function hideHover() {
      if (activeIdx >= 0) dots[activeIdx].classList.remove('active');
      activeIdx = -1;
      crosshair.classList.remove('is-visible');
      tooltip.classList.remove('is-visible');
    }

    svg.addEventListener('mousemove', (e) => showNearest(e.clientX));
    svg.addEventListener('mouseleave', hideHover);
    svg.addEventListener('touchmove', (e) => {
      if (e.touches && e.touches[0]) showNearest(e.touches[0].clientX);
    }, { passive: true });
    svg.addEventListener('touchend', hideHover);

    container.append(svg, tooltip);
  }

  function renderStats(data, notice) {
    const setText = (id, value) => {
      const el = document.getElementById(id);
      if (el) el.textContent = value;
    };
    const totalEvents = Object.values(data.by_component || {}).reduce((acc, v) => acc + (Number(v) || 0), 0);
    setText('stat-views', Number(data.page_views || 0).toLocaleString());
    setText('stat-downloads', Number(data.downloads || 0).toLocaleString());
    setText('stat-total-events', totalEvents.toLocaleString());
    const out = data.outcomes || {};
    setText('stat-success', `${Number(out.success_rate || 0).toFixed(2)}%`);
    setText('stat-components', String(Object.keys(data.by_component || {}).length));
    setText('stat-errors', Number(out.err || 0).toLocaleString());
    setText('dash-notice', notice);
    renderLineChart(document.getElementById('daily-chart'), data.daily, { isErr: false, unit: 'events' });
    renderLineChart(document.getElementById('daily-err-chart'), data.daily_errors, { isErr: true, unit: 'errors' });
    renderBars(document.getElementById('comp-bars'), data.by_component, false);
    renderBars(document.getElementById('event-bars'), data.by_event, false);
    renderBars(document.getElementById('err-bars'), data.errors, true);
  }

  function initDashboard() {
    const gate = document.getElementById('admin-gate');
    const content = document.getElementById('admin-content');
    const rangeBtns = Array.from(document.querySelectorAll('.range-btn[data-days]'));
    const refreshBtn = document.getElementById('refresh-btn');
    const logoutBtn = document.getElementById('logout-btn');
    if (!content) return;

    let selectedDays = '30';

    async function loadStats() {
      const res = await fetch(`/api/stats?days=${encodeURIComponent(selectedDays)}`, {
        credentials: 'same-origin',
      });
      if (res.status === 401 || res.status === 403) {
        location.href = '/auth.html?next=/dashboard.html';
        return;
      }
      const body = await res.json();
      if (!res.ok || !body.ok) {
        throw new Error(`HTTP ${res.status}`);
      }
      if (gate) gate.hidden = true;
      content.hidden = false;
      renderStats(body, `Live Cloudflare D1 data since ${body.since} (${body.days}d window).`);
    }

    rangeBtns.forEach((btn) => {
      btn.addEventListener('click', () => {
        selectedDays = btn.dataset.days;
        rangeBtns.forEach((b) => b.setAttribute('aria-pressed', b === btn ? 'true' : 'false'));
        loadStats().catch(() => {});
      });
    });
    if (refreshBtn) refreshBtn.addEventListener('click', () => loadStats().catch(() => {}));
    if (logoutBtn) {
      logoutBtn.addEventListener('click', async () => {
        await fetch('/api/auth/logout', { method: 'POST', credentials: 'same-origin' }).catch(() => {});
        location.href = '/';
      });
    }

    loadStats().catch((err) => {
      // Keep content hidden behind admin gate and surface non-auth errors.
      if (gate) {
        gate.hidden = false;
        const msg = document.getElementById('gate-msg');
        if (msg) {
          msg.textContent = err && err.message && err.message.startsWith('HTTP ')
            ? `Failed to load dashboard stats (${err.message}).`
            : 'Admin dashboard requires an authenticated admin session on the Cloudflare Worker deployment.';
        }
      }
      content.hidden = true;
    });
  }

  // --- Docs sidebar scroll-spy (highlights active section in TOC) ---
  function initDocsScrollSpy() {
    const links = Array.from(document.querySelectorAll('.docs-toc a[href^="#"]'));
    if (!links.length) return;
    const sections = links
      .map((a) => document.querySelector(a.getAttribute('href')))
      .filter(Boolean);
    if (!sections.length) return;

    function setActive(id) {
      links.forEach((a) => {
        a.classList.toggle('is-active', a.getAttribute('href') === `#${id}`);
      });
    }

    setActive(location.hash ? location.hash.slice(1) : sections[0].id);
    links.forEach((a) => {
      a.addEventListener('click', () => setActive(a.getAttribute('href').slice(1)));
    });

    if ('IntersectionObserver' in window) {
      const obs = new IntersectionObserver(
        (entries) => {
          const visible = entries
            .filter((e) => e.isIntersecting)
            .sort((a, b) => a.boundingClientRect.top - b.boundingClientRect.top);
          if (visible.length) setActive(visible[0].target.id);
        },
        { rootMargin: '-90px 0px -65% 0px', threshold: 0 },
      );
      sections.forEach((s) => obs.observe(s));
    }
  }

  document.addEventListener('DOMContentLoaded', () => {
    initTheme();
    initInstallTabs();
    initDocsScrollSpy();
    updateHeaderAuthState();
    initAuthPage();
    initProfilePage();
    initDashboard();
    if (document.body.dataset.trackView === 'true') {
      sendEvent('page_view');
    }
  });
})();
