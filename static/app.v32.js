(() => {
  'use strict';

  // ---------- State ----------
  let ws = null;
  let myId = null;
  let myColor = '#ccc';
  let players = [];
  let phase = 'lobby'; // lobby | playing | game_over
  let latestSnapshot = null;
  let lastAnnouncedLevel = 0;
  let reconnectTimer = null;
  let reconnectDelay = 800;
  let prevLines = 0;
  let prevLockedCount = 0;
  let prevPhase = 'lobby';
  let currentRoom = null;
  let rooms = [];
  let pendingRoomJoin = null;
  let bubbles = [];
  let bubbleFlash = null; // {kind, t}
  let endingAnimStart = 0;

  // ---------- Elements ----------
  const homeView = document.getElementById('homeView');
  const lobbyView = document.getElementById('lobbyView');
  const gameView = document.getElementById('gameView');
  const roomNameInput = document.getElementById('roomNameInput');
  const roomPasswordToggle = document.getElementById('roomPasswordToggle');
  const roomPasswordField = document.getElementById('roomPasswordField');
  const roomPasswordInput = document.getElementById('roomPasswordInput');
  const createRoomBtn = document.getElementById('createRoomBtn');
  const roomsListEl = document.getElementById('roomsList');
  const noRoomsNote = document.getElementById('noRoomsNote');
  const homeError = document.getElementById('homeError');
  const lobbyRoomName = document.getElementById('lobbyRoomName');
  const leaveRoomBtn = document.getElementById('leaveRoomBtn');
  const playersList = document.getElementById('playersList');
  const playersListGame = document.getElementById('playersListGame');
  const playerCountBadge = document.getElementById('playerCountBadge');
  const playerCountBadgeGame = document.getElementById('playerCountBadgeGame');
  const nameInput = document.getElementById('nameInput');
  const colorInput = document.getElementById('colorInput');
  const saveNameBtn = document.getElementById('saveNameBtn');
  const readyBtn = document.getElementById('readyBtn');
  const watchBtn = document.getElementById('watchBtn');
  const youColorSwatch = document.getElementById('youColorSwatch');
  const lobbyHint = document.getElementById('lobbyHint');
  const waitingNote = document.getElementById('waitingNote');
  const connectionPill = document.getElementById('connectionPill');
  const connectionText = document.getElementById('connectionText');
  const kickedNotice = document.getElementById('kickedNotice');
  const kickedMessage = document.getElementById('kickedMessage');
  const reconnectBtn = document.getElementById('reconnectBtn');

  const boardCanvas = document.getElementById('boardCanvas');
  const boardCtx = boardCanvas.getContext('2d');
  const previewCanvas = document.getElementById('previewCanvas');
  const previewCtx = previewCanvas.getContext('2d');

  const scoreValue = document.getElementById('scoreValue');
  const linesValue = document.getElementById('linesValue');
  const levelValue = document.getElementById('levelValue');
  const boardSubtitle = document.getElementById('boardSubtitle');
  const phaseChip = document.getElementById('phaseChip');

  const gameOverlay = document.getElementById('gameOverlay');
  const levelBanner = document.getElementById('levelBanner');
  const levelBannerText = document.getElementById('levelBannerText');
  const overlayEyebrow = document.getElementById('overlayEyebrow');
  const overlayTitle = document.getElementById('overlayTitle');
  const overlayMessage = document.getElementById('overlayMessage');
  const overlayLines = document.getElementById('overlayLines');
  const overlayLevel = document.getElementById('overlayLevel');
  const overlayPieces = document.getElementById('overlayPieces');
  const leaderboardEl = document.getElementById('leaderboard');
  const killerNote = document.getElementById('killerNote');
  const playAgainBtn = document.getElementById('playAgainBtn');
  const backToLobbyBtn = document.getElementById('backToLobbyBtn');

  // ---------- Tetromino shapes for preview ----------
  const SHAPES = {
    I: [[0,1],[1,1],[2,1],[3,1]],
    O: [[1,0],[2,0],[1,1],[2,1]],
    T: [[1,0],[0,1],[1,1],[2,1]],
    S: [[1,0],[2,0],[0,1],[1,1]],
    Z: [[0,0],[1,0],[1,1],[2,1]],
    J: [[0,0],[0,1],[1,1],[2,1]],
    L: [[2,0],[0,1],[1,1],[2,1]],
  };

  function isDarkMode() {
    return window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches;
  }

  // ---------- Sound (Web Audio, no assets) ----------
  let audioCtx = null;
  function ensureAudio() {
    if (!audioCtx) {
      const AC = window.AudioContext || window.webkitAudioContext;
      if (!AC) return null;
      audioCtx = new AC();
    }
    if (audioCtx.state === 'suspended') {
      audioCtx.resume().catch(() => {});
    }
    return audioCtx;
  }
  function beep({freq=440, dur=0.06, type='sine', vol=0.05, sweep=0, when=0}) {
    const ctx = ensureAudio();
    if (!ctx) return;
    const t0 = ctx.currentTime + when;
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = type;
    osc.frequency.setValueAtTime(freq, t0);
    if (sweep) osc.frequency.exponentialRampToValueAtTime(Math.max(40, freq + sweep), t0 + dur);
    gain.gain.setValueAtTime(0.0001, t0);
    gain.gain.exponentialRampToValueAtTime(vol, t0 + 0.01);
    gain.gain.exponentialRampToValueAtTime(0.0001, t0 + dur);
    osc.connect(gain).connect(ctx.destination);
    osc.start(t0);
    osc.stop(t0 + dur + 0.02);
  }
  function sfxMove() { beep({freq: 220, dur: 0.03, type:'square', vol:0.025}); }
  function sfxRotate() { beep({freq: 330, dur: 0.04, type:'square', vol:0.025}); }
  function sfxSoftDrop() { beep({freq: 160, dur: 0.025, type:'triangle', vol:0.02}); }
  function sfxHardDrop() { beep({freq: 120, dur: 0.08, type:'sawtooth', vol:0.035, sweep:-40}); }
  function sfxLock() { beep({freq: 180, dur: 0.07, type:'triangle', vol:0.04, sweep:-60}); }
  function sfxLineClear() { beep({freq: 520, dur: 0.08, type:'sine', vol:0.05}); beep({freq: 780, dur: 0.1, type:'sine', vol:0.05, when:0.06}); }
  function sfxGameOver() { beep({freq: 260, dur: 0.12, type:'triangle', vol:0.05, sweep:-120}); beep({freq: 160, dur: 0.18, type:'triangle', vol:0.04, when:0.1, sweep:-80}); }
  function sfxReady() { beep({freq: 440, dur: 0.06, type:'sine', vol:0.04}); beep({freq: 660, dur: 0.08, type:'sine', vol:0.04, when:0.05}); }
  function sfxLevelUp() {
    beep({freq: 523, dur: 0.08, type:'sine', vol:0.05});
    beep({freq: 659, dur: 0.08, type:'sine', vol:0.05, when:0.07});
    beep({freq: 784, dur: 0.14, type:'sine', vol:0.06, when:0.14});
  }

  const BUBBLE_COLORS = {
    black:'#3f3f46', white:'#e7ecef', red:'#e86b6b', orange:'#f2a65a',
    purple:'#b08ae6', yellow:'#f2d96b', brown:'#a07a5a', blue:'#6faee6',
    green:'#7fc98a', grey:'#9a9a9a', beige:'#e8d8bf'
  };
  const BUBBLE_NAMES = {
    black:'faster', white:'slower', red:'chomper', orange:'morpher',
    purple:'switcher', yellow:'lifter', brown:'downer', blue:'longy',
    green:'sweeper', grey:'poofer', beige:'liney'
  };

  function sfxBubble(kind) {
    const map = {
      black:[120,0.12,'sawtooth'], white:[520,0.16,'sine'], red:[180,0.08,'square'],
      orange:[340,0.08,'triangle'], purple:[260,0.1,'sine'], yellow:[660,0.08,'triangle'],
      brown:[100,0.1,'square'], blue:[440,0.07,'sine'], green:[300,0.09,'triangle'],
      grey:[200,0.18,'sine'], beige:[380,0.07,'triangle']
    };
    const m = map[kind] || [400,0.08,'sine'];
    beep({freq:m[0], dur:m[1], type:m[2], vol:0.05});
    beep({freq:m[0]*1.5, dur:m[1]*0.7, type:'sine', vol:0.03, when:0.03});
  }

  function flashBoardForBubble(kind) {
    const wrap = document.querySelector('.board-wrap');
    if (!wrap) return;
    const color = BUBBLE_COLORS[kind] || '#fff';
    wrap.style.transition = 'box-shadow 0.08s ease, background 0.08s ease';
    wrap.style.boxShadow = '0 0 0 3px ' + color + '55, 0 0 30px ' + color + '44 inset';
    wrap.style.background = color + '18';
    setTimeout(() => { wrap.style.boxShadow = ''; wrap.style.background = ''; }, 180);
  }
  function playInputSound(action) {
    if (action === 'left' || action === 'right') sfxMove();
    else if (action === 'rotate') sfxRotate();
    else if (action === 'soft_drop') sfxSoftDrop();
    else if (action === 'hard_drop') sfxHardDrop();
  }

  const SHAPE_CELLS = {
    I: [[[0,1],[1,1],[2,1],[3,1]], [[2,0],[2,1],[2,2],[2,3]], [[0,2],[1,2],[2,2],[3,2]], [[1,0],[1,1],[1,2],[1,3]]],
    O: [[[1,0],[2,0],[1,1],[2,1]], [[1,0],[2,0],[1,1],[2,1]], [[1,0],[2,0],[1,1],[2,1]], [[1,0],[2,0],[1,1],[2,1]]],
    T: [[[1,0],[0,1],[1,1],[2,1]], [[1,0],[1,1],[2,1],[1,2]], [[0,1],[1,1],[2,1],[1,2]], [[1,0],[0,1],[1,1],[1,2]]],
    S: [[[1,0],[2,0],[0,1],[1,1]], [[1,0],[1,1],[2,1],[2,2]], [[1,1],[2,1],[0,2],[1,2]], [[0,0],[0,1],[1,1],[1,2]]],
    Z: [[[0,0],[1,0],[1,1],[2,1]], [[2,0],[1,1],[2,1],[1,2]], [[0,1],[1,1],[1,2],[2,2]], [[1,0],[0,1],[1,1],[0,2]]],
    J: [[[0,0],[0,1],[1,1],[2,1]], [[1,0],[2,0],[1,1],[1,2]], [[0,1],[1,1],[2,1],[2,2]], [[1,0],[1,1],[0,2],[1,2]]],
    L: [[[2,0],[0,1],[1,1],[2,1]], [[1,0],[1,1],[1,2],[2,2]], [[0,1],[1,1],[2,1],[0,2]], [[0,0],[1,0],[1,1],[1,2]]]
  };

  function shapeCells(kind, rotation) {
    const s = SHAPE_CELLS[kind];
    if (!s) return null;
    return s[((rotation % 4) + 4) % 4];
  }

  function canPlaceLocal(snap, kind, rotation, x, y, ownerId) {
    const cells = shapeCells(kind, rotation);
    if (!cells) return false;
    const w = snap.board_width;
    const h = snap.board_height;
    const locked = snap.locked || [];
    for (const [dx, dy] of cells) {
      const cx = x + dx;
      const cy = y + dy;
      if (cx < 0 || cx >= w || cy >= h) return false;
      if (cy >= 0 && locked[cy * w + cx]) return false;
      for (const other of (snap.active_pieces || [])) {
        if (other.owner_id === ownerId) continue;
        for (const oc of (other.cells || [])) {
          if (oc[0] === cx && oc[1] === cy) return false;
        }
      }
    }
    return true;
  }

  function optimisticInput(action) {
    if (!latestSnapshot || !myId) return false;
    const snap = latestSnapshot;
    const piece = (snap.active_pieces || []).find(p => p.owner_id === myId);
    if (!piece || !piece.kind) return false;
    if (piece.rotation === undefined || piece.x === undefined || piece.y === undefined) return false;
    const kind = piece.kind;
    let rot = ((piece.rotation % 4) + 4) % 4;
    let x = piece.x;
    let y = piece.y;
    const apply = (nx, ny, nr) => {
      if (!canPlaceLocal(snap, kind, nr, nx, ny, myId)) return false;
      piece.x = nx; piece.y = ny; piece.rotation = nr;
      piece.cells = shapeCells(kind, nr).map(([dx,dy]) => [nx+dx, ny+dy]);
      return true;
    };
    if (action === 'left') return apply(x - 1, y, rot);
    if (action === 'right') return apply(x + 1, y, rot);
    if (action === 'soft_drop') return apply(x, y + 1, rot);
    if (action === 'rotate') {
      const nr = (rot + 1) % 4;
      for (const [kx, ky] of [[0,0],[-1,0],[1,0],[-2,0],[2,0],[0,-1]]) {
        if (apply(x+kx, y+ky, nr)) return true;
      }
      return false;
    }
    if (action === 'hard_drop') {
      // Don't predict hard drop locally; server resolves collisions/locks authoritatively.
      return false;
    }
    return false;
  }

  // ---------- Connection ----------
  function wsUrl() {
    const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
    return proto + '//' + window.location.host + '/ws';
  }

  function setConnection(status, text) {
    connectionPill.classList.remove('ok', 'bad');
    if (status) connectionPill.classList.add(status);
    connectionText.textContent = text;
  }

  function getOrCreatePlayerId() {
    let id = localStorage.getItem('frentris_player_id');
    if (!id) {
      id = (crypto.randomUUID ? crypto.randomUUID() : ('p_' + Math.random().toString(16).slice(2) + Date.now().toString(16)));
      localStorage.setItem('frentris_player_id', id);
    }
    return id;
  }

  function connect() {
    if (ws && (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING)) return;
    setConnection('', 'Connecting...');
    ws = new WebSocket(wsUrl());

    ws.onopen = () => {
      setConnection('ok', 'Connected');
      reconnectDelay = 800;
      hideKickedNotice();
      const saved = localStorage.getItem('frentris_name');
      const playerId = getOrCreatePlayerId();
      send({ type: 'hello', name: saved || undefined, player_id: playerId });
    };

    ws.onmessage = (ev) => {
      let msg;
      try { msg = JSON.parse(ev.data); } catch { return; }
      handleMessage(msg);
    };

    ws.onclose = () => {
      setConnection('bad', 'Disconnected — retrying...');
      scheduleReconnect();
    };

    ws.onerror = () => {
      try { ws.close(); } catch {}
    };
  }

  function scheduleReconnect() {
    if (reconnectTimer) return;
    reconnectTimer = setTimeout(() => {
      reconnectTimer = null;
      reconnectDelay = Math.min(reconnectDelay * 1.5, 5000);
      connect();
    }, reconnectDelay);
  }

  function send(obj) {
    if (ws && ws.readyState === WebSocket.OPEN) {
      ws.send(JSON.stringify(obj));
    }
  }

  // ---------- Message handling ----------
  function roomFromHash() {
    const h = location.hash || '';
    const m = h.match(/^#\/room\/(.+)$/);
    if (!m) return null;
    try { return decodeURIComponent(m[1]); } catch { return m[1]; }
  }
  function setRoomHash(name) {
    const want = '#/room/' + encodeURIComponent(name);
    if (location.hash !== want) location.hash = want;
  }
  function clearRoomHash() {
    if (location.hash) history.replaceState(null, '', location.pathname + location.search);
  }
  function saveRoomPassword(name, pw) {
    try { localStorage.setItem('frentris_room_pw:' + name, pw); } catch {}
  }
  function getRoomPassword(name) {
    try { return localStorage.getItem('frentris_room_pw:' + name) || ''; } catch { return ''; }
  }
  function showHomeError(msg) { homeError.textContent = msg || ''; }

  function renderRooms() {
    noRoomsNote.style.display = rooms.length ? 'none' : 'block';
    roomsListEl.innerHTML = rooms.map(r => {
      const lock = r.has_password ? '<span class="room-lock">🔒 Password protected</span>' : '<span class="room-lock muted">Open room</span>';
      const canDelete = (r.player_count || 0) === 0;
      return '<li class="player-row room-row room-row-btn" role="button" tabindex="0" data-join-room="' + escapeHtml(r.name) + '" data-has-password="' + (r.has_password ? '1' : '0') + '">' +
        '<div class="player-main">' +
          '<div class="player-name-line"><span class="player-name">' + escapeHtml(r.name) + '</span></div>' +
          '<div class="player-ip">' + r.player_count + ' player' + (r.player_count === 1 ? '' : 's') + ' · ' + lock + '</div>' +
        '</div>' +
        (canDelete ? '<button class="btn-delete-room" type="button" data-delete-room="' + escapeHtml(r.name) + '">Delete</button>' : '') +
        '<span class="room-join-cta">Join →</span>' +
      '</li>';
    }).join('');
  }

  function requestJoinRoom(name, password, remember) {
    pendingRoomJoin = { name, password: password || '' };
    if (remember && password) saveRoomPassword(name, password);
    send({ type: 'join_room', name, password: password || null });
  }

  function handleMessage(msg) {
    switch (msg.type) {
      case 'rooms_list':
        rooms = msg.rooms || [];
        renderRooms();
        // If URL points to a room and we're not in one, try to join.
        if (!currentRoom) {
          const wanted = roomFromHash();
          if (wanted) {
            const known = rooms.find(r => r.name === wanted);
            const pw = getRoomPassword(wanted);
            if (known && known.has_password && !pw) {
              if (!window.__frentrisAskedRoomPw || window.__frentrisAskedRoomPw !== wanted) {
                window.__frentrisAskedRoomPw = wanted;
                const entered = window.prompt('Enter password for room "' + wanted + '":') || '';
                if (entered) { showHomeError(''); requestJoinRoom(wanted, entered, true); }
                else { showHomeError('Room "' + wanted + '" needs a password.'); }
              }
            } else if (!pendingRoomJoin) {
              requestJoinRoom(wanted, pw, false);
            }
          }
        }
        syncView();
        break;
      case 'room_joined':
        // handled by welcome
        break;
      case 'welcome':
        myId = msg.you.id;
        myColor = msg.you.color;
        players = msg.players || [];
        phase = msg.phase || 'lobby';
        currentRoom = msg.room || currentRoom;
        if (currentRoom) { setRoomHash(currentRoom); localStorage.setItem('frentris_last_room', currentRoom); }
        showHomeError('');
        hideKickedNotice();
        pendingRoomJoin = null;
        if (msg.you.name) {
          nameInput.value = msg.you.name;
          if (!localStorage.getItem('frentris_name')) {
            localStorage.setItem('frentris_name', msg.you.name);
          }
        }
        youColorSwatch.style.background = myColor;
        if (colorInput) colorInput.value = myColor;

        // Restore saved color preference
        const savedColor = localStorage.getItem('frentris_color');
        if (savedColor && /^#[0-9a-fA-F]{6}$/.test(savedColor)) {
          myColor = savedColor;
          youColorSwatch.style.background = savedColor;
          if (colorInput) colorInput.value = savedColor;
          send({ type: 'set_color', color: savedColor });
        } else {
          localStorage.setItem('frentris_color', myColor);
        }

        if (msg.game) {
          latestSnapshot = msg.game;
          applySnapshot(msg.game);
        }
        syncView();
        renderPlayers();
        break;

      case 'lobby_update':
        players = msg.players || players;
        phase = msg.phase || phase;
        if (msg.room) currentRoom = msg.room;
        // if we got a lobby update while in game_over phase locally, respect server
        if (phase === 'lobby') {
          latestSnapshot = null;
          lastAnnouncedLevel = 0;
          hideLevelBanner();
          hideOverlay();
        }
        syncMyNameFromPlayers();
        syncView();
        renderPlayers();
        updatePlayAgainButton();
        break;

      case 'game_start':
        phase = 'playing';
        hideOverlay();
        prevLines = 0;
        prevLockedCount = 0;
        lastAnnouncedLevel = 0;
        if (levelBanner) levelBanner.classList.add('hidden');
        { const bw = boardCanvas ? boardCanvas.closest('.board-wrap') : null; if (bw) bw.classList.remove('level-paused'); }
        sfxReady();
        syncView();
        renderPlayers();
        break;

      case 'state':
        if (msg.snapshot) {
          latestSnapshot = msg.snapshot;
          applySnapshot(msg.snapshot);
        }
        break;

      case 'game_over':
        phase = 'game_over';
        sfxGameOver();
        showGameOver(msg);
        syncView();
        renderPlayers();
        break;

      case 'kicked':
        // Kicked from room -> go back to home view
        currentRoom = null;
        phase = 'lobby';
        players = [];
        latestSnapshot = null;
        lastAnnouncedLevel = 0;
        hideLevelBanner();
        hideOverlay();
        clearRoomHash();
        showKickedNotice(msg.message || 'You were kicked from the lobby.');
        syncView();
        renderPlayers();
        renderRooms();
        send({ type: 'list_rooms' });
        break;

      case 'bubble_hit':
        sfxBubble(msg.kind);
        bubbleFlash = { kind: msg.kind, t: Date.now() };
        flashBoardForBubble(msg.kind);
        break;

      case 'error':
        console.warn('Server error:', msg.message);
        pendingRoomJoin = null;
        if (!currentRoom) {
          showHomeError(msg.message || 'Something went wrong.');
        } else {
          lobbyHint.textContent = msg.message || 'Something went wrong.';
        }
        break;
    }
  }

  function applySnapshot(snap) {
    const prev = phase;
    players = snap.players || players;
    phase = snap.phase || phase;
    bubbles = snap.bubbles || [];
    if (phase === 'ending' && prev !== 'ending') {
      endingAnimStart = Date.now();
    }
    if (phase !== 'ending') { /* keep endingAnimStart until reset */ }
    if (snap.you) myId = snap.you;
    const me = players.find(p => p.id === myId);
    if (me) {
      const savedColor = localStorage.getItem('frentris_color');
      const hasSavedColor = savedColor && /^#[0-9a-fA-F]{6}$/.test(savedColor);
      const colorToUse = hasSavedColor ? savedColor : (me.color || myColor);
      myColor = colorToUse;
      youColorSwatch.style.background = colorToUse;
      if (colorInput && document.activeElement !== colorInput) {
        colorInput.value = colorToUse;
      }
      if (!hasSavedColor && me.color) {
        localStorage.setItem('frentris_color', me.color);
      }
      // If we have a saved color but server doesn't match yet, tell server.
      if (hasSavedColor && me.color && me.color.toLowerCase() !== savedColor.toLowerCase()) {
        send({ type: 'set_color', color: savedColor });
      }
      if (document.activeElement !== nameInput) {
        nameInput.value = me.name;
      }
      if (me.name) {
        localStorage.setItem('frentris_name', me.name);
      }
    }
    // sound cues
    const lockedCount = (snap.locked || []).filter(Boolean).length;
    if (phase === 'playing' && latestSnapshot) {
      if ((snap.lines || 0) > prevLines) sfxLineClear();
      else if (lockedCount > prevLockedCount) sfxLock();
    }
    prevLines = snap.lines || 0;
    prevLockedCount = lockedCount;
    prevPhase = phase;

    syncView();
    renderPlayers();
    renderGame(snap);
  }

  // ---------- View / Lobby ----------
  function syncMyNameFromPlayers() {
    const me = players.find(p => p.id === myId);
    if (me && me.name) {
      if (document.activeElement !== nameInput) {
        nameInput.value = me.name;
      }
      localStorage.setItem('frentris_name', me.name);
    }
  }

  function syncView() {
    const inRoom = !!currentRoom;
    const inGame = inRoom && (phase === 'playing' || phase === 'game_over' || phase === 'ending');
    homeView.classList.toggle('hidden', inRoom);
    lobbyView.classList.toggle('hidden', !inRoom || inGame);
    gameView.classList.toggle('hidden', !inGame);

    lobbyRoomName.textContent = currentRoom ? ('Room: ' + currentRoom) : 'Lobby';

    const me = players.find(p => p.id === myId);
    if (me) {
      readyBtn.textContent = me.ready ? "Ready! (click to unready)" : "Ready to Play!";
      readyBtn.classList.toggle('ready', !!me.ready);
      watchBtn.textContent = me.watching ? "Watching (click to stop)" : "I'll just watch";
      watchBtn.classList.toggle('active-watch', !!me.watching);
      const savedColor = localStorage.getItem('frentris_color');
      const hasSavedColor = savedColor && /^#[0-9a-fA-F]{6}$/.test(savedColor);
      const colorToUse = hasSavedColor ? savedColor : (me.color || myColor);
      myColor = colorToUse;
      youColorSwatch.style.background = colorToUse;
      if (colorInput && document.activeElement !== colorInput) {
        colorInput.value = colorToUse;
      }
      if (hasSavedColor && me.color && me.color.toLowerCase() !== savedColor.toLowerCase()) {
        send({ type: 'set_color', color: savedColor });
      }
    }

    const connected = players.filter(p => p.connected);
    if (phase === 'lobby') {
      const activePlayers = connected.filter(p => !p.watching);
      if (activePlayers.length === 0) {
        lobbyHint.textContent = 'Waiting for players... (watchers don\'t count).';
      } else {
        const readyCount = activePlayers.filter(p => p.ready).length;
        const watchingCount = connected.length - activePlayers.length;
        lobbyHint.textContent = readyCount + ' of ' + activePlayers.length + ' players ready.' + (watchingCount ? (' ' + watchingCount + ' watching.') : '') + ' The game starts when everyone who is playing is ready.';
      }
    }

    phaseChip.textContent = phase === 'playing' ? 'Playing' : (phase === 'ending' ? 'Game over...' : (phase === 'game_over' ? 'Round over' : 'Lobby'));
  }

  function renderPlayers() {
    const connected = players.filter(p => p.connected);
    playerCountBadge.textContent = String(connected.length);
    playerCountBadgeGame.textContent = String(connected.length);
    waitingNote.style.display = connected.length === 0 ? 'block' : 'none';

    const html = connected.map(p => playerRowHtml(p)).join('');
    playersList.innerHTML = html;
    playersListGame.innerHTML = html;
  }

  function playerRowHtml(p) {
    const isMe = p.id === myId;
    const watching = !!p.watching;
    const readyClass = p.ready ? 'ready' : (watching ? 'watching' : '');
    const readyText = p.ready ? 'Ready' : (watching ? 'Watching' : 'Not ready');
    const scores = Array.isArray(p.recent_scores) ? p.recent_scores : [];
    const scoresText = scores.length ? ('Recent: ' + scores.slice(-5).join(', ')) : 'No games yet';
    const showKick = phase === 'lobby' && !isMe;
    return '<li class="player-row">' +
      '<span class="player-swatch" style="background:' + escapeHtml(p.color) + '"></span>' +
      '<div class="player-main">' +
        '<div class="player-name-line">' +
          '<span class="player-name">' + escapeHtml(p.name) + '</span>' +
          (isMe ? '<span class="player-you">you</span>' : '') +
        '</div>' +
        '<div class="player-ip">' + escapeHtml(scoresText) + '</div>' +
      '</div>' +
      (showKick ? '<button class="btn-kick" data-kick-id="' + escapeHtml(p.id) + '" type="button">Kick</button>' : '') +
      '<span class="player-status ' + readyClass + '">' + readyText + '</span>' +
    '</li>';
  }

  function escapeHtml(s) {
    return String(s)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#39;');
  }

  // ---------- Game rendering ----------
  function renderGame(snap) {
    if (!snap) return;
    scoreValue.textContent = String(snap.score);
    linesValue.textContent = String(snap.lines);
    levelValue.textContent = String(snap.level);
    boardSubtitle.textContent = 'Shared board · ' + snap.board_width + '×' + snap.board_height + ' · ' + players.filter(p=>p.connected).length + ' player(s)';

    const bannerLevel = snap.level_banner || null;
    const boardWrap = boardCanvas ? boardCanvas.closest('.board-wrap') : null;
    if (bannerLevel) {
      if (lastAnnouncedLevel !== bannerLevel) {
        if (lastAnnouncedLevel > 0 && bannerLevel > lastAnnouncedLevel) sfxLevelUp();
        lastAnnouncedLevel = bannerLevel;
      }
      if (levelBannerText) levelBannerText.textContent = 'Level ' + bannerLevel;
      if (levelBanner) levelBanner.classList.remove('hidden');
      if (boardWrap) boardWrap.classList.add('level-paused');
    } else {
      if (levelBanner) levelBanner.classList.add('hidden');
      if (boardWrap) boardWrap.classList.remove('level-paused');
      if (snap.level) lastAnnouncedLevel = Math.max(lastAnnouncedLevel || 0, snap.level);
    }

    renderBoard(snap);
    renderPreview(snap);
  }

  function renderBoard(snap) {
    const w = snap.board_width;
    const h = snap.board_height;
    // Compute cell size to fit nicely
    const maxW = Math.min(980, window.innerWidth - 420);
    const maxH = Math.max(360, window.innerHeight - 260);
    let cell = Math.floor(Math.min(maxW / w, maxH / h, 28));
    cell = Math.max(14, Math.min(cell, 32));

    const pad = 2;
    boardCanvas.width = w * cell + pad * 2;
    boardCanvas.height = h * cell + pad * 2;
    boardCanvas.style.aspectRatio = boardCanvas.width + ' / ' + boardCanvas.height;

    const ctx = boardCtx;
    ctx.clearRect(0, 0, boardCanvas.width, boardCanvas.height);

    const dark = isDarkMode();
    const ending = (phase === 'ending');
    const endT = ending ? ((Date.now() - endingAnimStart) / 1000) : 0;
    const shake = ending ? Math.min(6, 2 + endT * 2) : 0;
    const sx = ending ? (Math.sin(Date.now() / 40) * shake) : 0;
    const sy = ending ? (Math.cos(Date.now() / 55) * shake) : 0;

    ctx.save();
    ctx.translate(sx, sy);

    // Background
    ctx.fillStyle = dark ? '#2f2c35' : '#fbf8f5';
    ctx.fillRect(0, 0, boardCanvas.width, boardCanvas.height);

    // Grid
    ctx.strokeStyle = dark ? '#3f3b46' : '#efe8e1';
    ctx.lineWidth = 1;
    for (let x = 0; x <= w; x++) {
      const px = pad + x * cell + 0.5;
      ctx.beginPath(); ctx.moveTo(px, pad); ctx.lineTo(px, pad + h * cell); ctx.stroke();
    }
    for (let y = 0; y <= h; y++) {
      const py = pad + y * cell + 0.5;
      ctx.beginPath(); ctx.moveTo(pad, py); ctx.lineTo(pad + w * cell, py); ctx.stroke();
    }

    // Locked cells
    const locked = snap.locked || [];
    const rainbow = ['#f2c6b3','#b9ddd1','#cfc6ec','#f3dfb8','#f2a6a6','#a8d8ea','#b8e0a8','#ffd59e'];
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        const cellData = locked[y * w + x];
        if (cellData) {
          let color = cellData.color;
          if (ending) {
            const idx = Math.floor((x * 7 + y * 13 + Math.floor(Date.now()/80)) % rainbow.length);
            color = rainbow[(idx + rainbow.length) % rainbow.length];
          }
          const dropY = ending ? Math.min(cell * 0.6, endT * 18 * ((y % 3) * 0.15 + 0.2)) : 0;
          drawCell(ctx, x, y, cell, pad, color, 1.0, false, 0, dropY);
        }
      }
    }

    // Next-piece hints near spawn points (small, at top)
    const previews = snap.previews || {};
    const spawnXs = snap.spawn_xs || {};
    for (const p of (snap.players || [])) {
      if (!p.connected) continue;
      const kind = previews[p.id];
      const sx = spawnXs[p.id];
      if (!kind || sx === undefined || sx === null || !shapeCells(kind, 0)) continue;
      const cells = shapeCells(kind, 0);
      const mini = Math.max(3, Math.floor(cell * 0.32));
      ctx.save();
      ctx.globalAlpha = p.id === myId ? 0.45 : 0.28;
      ctx.fillStyle = p.color || '#bbb';
      for (const [dx, dy] of cells) {
        const gx = (Number(sx) + dx);
        const gy = dy;
        const px = pad + gx * cell + Math.floor((cell - mini) / 2);
        const py = pad + gy * mini + 3;
        ctx.fillRect(px, py, mini, mini);
      }
      ctx.restore();
    }

    // Bubbles
    drawBubbles(ctx, snap.bubbles || bubbles || [], cell, pad);

    // Active pieces
    const active = snap.active_pieces || [];
    // draw others first, then own piece on top
    const ordered = active.slice().sort((a, b) => (a.owner_id === myId ? 1 : 0) - (b.owner_id === myId ? 1 : 0));
    for (const piece of ordered) {
      const isMe = piece.owner_id === myId;
      const isChomping = !!piece.chomping;
      const blink = isChomping ? (0.35 + 0.65 * (0.5 + 0.5 * Math.sin(Date.now() / 70))) : 1.0;
      for (const coord of (piece.cells || [])) {
        const x = coord[0];
        const y = coord[1];
        if (y < 0) continue;
        drawCell(ctx, x, y, cell, pad, piece.color, blink, isMe || isChomping);
      }
    }

    // Player name labels above active pieces
    const nameById = {};
    for (const p of (snap.players || [])) nameById[p.id] = p.name || '';
    ctx.save();
    const fontSize = Math.max(9, Math.min(12, Math.floor(cell * 0.52)));
    ctx.font = `300 ${fontSize}px Nunito, sans-serif`;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'bottom';
    ctx.fillStyle = dark ? 'rgba(235, 230, 224, 0.62)' : 'rgba(70, 62, 72, 0.55)';
    for (const piece of ordered) {
      const name = nameById[piece.owner_id];
      if (!name) continue;
      const cells = piece.cells || [];
      if (cells.length === 0) continue;
      let minX = Infinity, maxX = -Infinity, minVisibleY = Infinity;
      for (const coord of cells) {
        const cy = coord[1];
        const cx = coord[0];
        if (cy >= 0 && cy < minVisibleY) minVisibleY = cy;
        if (cx < minX) minX = cx;
        if (cx > maxX) maxX = cx;
      }
      if (minVisibleY === Infinity) continue;
      const centerX = pad + ((minX + maxX + 1) / 2) * cell;
      const labelY = Math.max(fontSize + 1, pad + minVisibleY * cell - 1);
      ctx.fillText(name, centerX, labelY);
    }
    ctx.restore();

    // Subtle board border
    ctx.strokeStyle = dark ? '#5a5563' : '#dccfc6';
    ctx.lineWidth = 2;
    ctx.strokeRect(pad, pad, w * cell, h * cell);

    if (ending) {
      ctx.fillStyle = dark ? 'rgba(255,255,255,0.04)' : 'rgba(255,255,255,0.10)';
      ctx.fillRect(pad, pad, w * cell, h * cell);
    }
    ctx.restore();
  }

  function drawBubbles(ctx, list, cell, pad) {
    const t = Date.now() / 1000;
    for (const b of list) {
      const x = b.x, y = b.y;
      if (y < 0) continue;
      const cx = pad + x * cell + cell / 2;
      const cy = pad + y * cell + cell / 2;
      const wobX = Math.sin(t * 2.2 + x * 0.7 + y * 0.3) * 1.5;
      const wobY = Math.cos(t * 2.0 + x * 0.4 + y * 0.9) * 1.5;
      const r = Math.max(4, cell * 0.34 + Math.sin(t * 3 + x + y) * 0.8);
      const color = BUBBLE_COLORS[b.kind] || '#ccc';
      ctx.save();
      // glow
      ctx.shadowColor = color;
      ctx.shadowBlur = 10;
      ctx.globalAlpha = 0.28;
      ctx.fillStyle = color;
      ctx.beginPath(); ctx.arc(cx + wobX, cy + wobY, r + 3, 0, Math.PI * 2); ctx.fill();
      // bubble
      ctx.globalAlpha = 0.72;
      ctx.fillStyle = color;
      ctx.beginPath(); ctx.arc(cx + wobX, cy + wobY, r, 0, Math.PI * 2); ctx.fill();
      // highlight
      ctx.shadowBlur = 0;
      ctx.globalAlpha = 0.55;
      ctx.fillStyle = '#ffffff';
      ctx.beginPath(); ctx.arc(cx + wobX - r*0.28, cy + wobY - r*0.28, Math.max(1.5, r*0.28), 0, Math.PI*2); ctx.fill();
      // ring
      ctx.globalAlpha = 0.9;
      ctx.strokeStyle = (b.kind === 'white') ? '#b9c7d3' : ((b.kind === 'black') ? '#1f1f24' : color);
      ctx.lineWidth = 1.2;
      ctx.beginPath(); ctx.arc(cx + wobX, cy + wobY, r, 0, Math.PI * 2); ctx.stroke();
      // name
      const label = BUBBLE_NAMES[b.kind];
      if (label) {
        const dark = isDarkMode();
        const fontSize = Math.max(7, Math.min(10, Math.floor(cell * 0.38)));
        ctx.shadowBlur = 0;
        ctx.globalAlpha = 0.92;
        ctx.fillStyle = dark ? 'rgba(245,241,236,0.95)' : 'rgba(50,44,52,0.88)';
        ctx.font = `300 ${fontSize}px Nunito, sans-serif`;
        ctx.textAlign = 'center';
        ctx.textBaseline = 'top';
        ctx.fillText(label, cx + wobX, cy + wobY + r + 5);
      }
      ctx.restore();
    }
  }

  function drawCell(ctx, x, y, cell, pad, color, alpha, highlight, ox=0, oy=0) {
    const px = pad + x * cell + ox;
    const py = pad + y * cell + oy;
    const gap = 2;
    const size = cell - gap * 2;
    if (size <= 2) return;

    ctx.save();
    ctx.globalAlpha = alpha;
    // fill
    ctx.fillStyle = color;
    roundRect(ctx, px + gap, py + gap, size, size, Math.max(3, Math.floor(size * 0.22)));
    ctx.fill();

    // inner highlight for a soft flat look
    ctx.globalAlpha = alpha * 0.25;
    ctx.fillStyle = '#ffffff';
    roundRect(ctx, px + gap + 2, py + gap + 2, Math.max(2, size - 6), Math.max(2, Math.floor(size * 0.35)), 3);
    ctx.fill();

    // outline
    ctx.globalAlpha = alpha * 0.35;
    ctx.strokeStyle = '#5a4f58';
    ctx.lineWidth = 1;
    roundRect(ctx, px + gap + 0.5, py + gap + 0.5, size - 1, size - 1, Math.max(3, Math.floor(size * 0.22)));
    ctx.stroke();

    if (highlight) {
      ctx.globalAlpha = 0.45;
      ctx.strokeStyle = '#ffffff';
      ctx.lineWidth = 2;
      roundRect(ctx, px + gap + 2, py + gap + 2, size - 4, size - 4, Math.max(2, Math.floor(size * 0.18)));
      ctx.stroke();
    }
    ctx.restore();
  }

  function roundRect(ctx, x, y, w, h, r) {
    r = Math.min(r, w / 2, h / 2);
    ctx.beginPath();
    ctx.moveTo(x + r, y);
    ctx.arcTo(x + w, y, x + w, y + h, r);
    ctx.arcTo(x + w, y + h, x, y + h, r);
    ctx.arcTo(x, y + h, x, y, r);
    ctx.arcTo(x, y, x + w, y, r);
    ctx.closePath();
  }

  function renderPreview(snap) {
    const ctx = previewCtx;
    const W = previewCanvas.width;
    const H = previewCanvas.height;
    ctx.clearRect(0, 0, W, H);
    const dark = isDarkMode();
    ctx.fillStyle = dark ? '#35323c' : '#fcf9f7';
    ctx.fillRect(0, 0, W, H);

    const previews = snap.previews || {};
    const kind = previews[myId];
    if (!kind || !SHAPES[kind]) {
      ctx.fillStyle = '#b8b2bc';
      ctx.font = '700 14px Nunito, sans-serif';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(phase === 'playing' ? '...' : 'Ready?', W / 2, H / 2);
      return;
    }

    const shape = SHAPES[kind];
    let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
    for (const [x, y] of shape) {
      minX = Math.min(minX, x); maxX = Math.max(maxX, x);
      minY = Math.min(minY, y); maxY = Math.max(maxY, y);
    }
    const sw = maxX - minX + 1;
    const sh = maxY - minY + 1;
    const cell = 24;
    const totalW = sw * cell;
    const totalH = sh * cell;
    const ox = Math.floor((W - totalW) / 2) - minX * cell;
    const oy = Math.floor((H - totalH) / 2) - minY * cell;

    const me = players.find(p => p.id === myId);
    const color = (me && me.color) || myColor || '#cfc6ec';

    for (const [x, y] of shape) {
      drawPreviewCell(ctx, ox + x * cell, oy + y * cell, cell, color);
    }
  }

  function drawPreviewCell(ctx, px, py, cell, color) {
    const gap = 2;
    const size = cell - gap * 2;
    if (size <= 2) return;
    ctx.save();
    ctx.fillStyle = color;
    roundRect(ctx, px + gap, py + gap, size, size, Math.max(3, Math.floor(size * 0.22)));
    ctx.fill();
    ctx.globalAlpha = 0.25;
    ctx.fillStyle = '#ffffff';
    roundRect(ctx, px + gap + 2, py + gap + 2, Math.max(2, size - 6), Math.max(2, Math.floor(size * 0.35)), 3);
    ctx.fill();
    ctx.globalAlpha = 0.35;
    ctx.strokeStyle = '#5a4f58';
    ctx.lineWidth = 1;
    roundRect(ctx, px + gap + 0.5, py + gap + 0.5, size - 1, size - 1, Math.max(3, Math.floor(size * 0.22)));
    ctx.stroke();
    ctx.restore();
  }

  // ---------- Overlay ----------
  function showGameOver(msg) {
    const score = msg.score || 0;
    const lines = msg.lines || 0;
    const level = msg.level || 1;
    const scores = msg.scores || {};
    const killerId = msg.killer_id || null;

    overlayEyebrow.textContent = 'Round over';
    overlayTitle.textContent = 'Game over';
    overlayMessage.textContent = 'The board filled up! Nice teamwork (or beautiful chaos).';
    overlayLines.textContent = String(lines);
    overlayLevel.textContent = String(level);

    // total pieces placed (before killer penalty)
    let totalPieces = 0;
    for (const id in scores) {
      const raw = Number(scores[id] || 0);
      const pieces = (id === killerId) ? (raw + 20) : raw;
      if (pieces > 0) totalPieces += pieces;
    }
    overlayPieces.textContent = String(totalPieces);

    // Leaderboard
    const rows = players.map(p => ({
      id: p.id,
      name: p.name,
      color: p.color,
      ip: p.ip,
      points: (scores[p.id] !== undefined ? scores[p.id] : 0),
      isKiller: p.id === killerId,
      isMe: p.id === myId,
    }));
    // include any scored ids not in players list
    for (const id in scores) {
      if (!rows.find(r => r.id === id)) {
        rows.push({id, name: 'Player', color: '#bbb', ip:'', points: scores[id], isKiller: id === killerId, isMe: id === myId});
      }
    }
    rows.sort((a,b) => b.points - a.points || a.name.localeCompare(b.name));

    leaderboardEl.innerHTML = rows.map((r, i) => {
      const medal = i === 0 ? '🏆 ' : '';
      const killerTag = r.isKiller ? '<span class="killer-tag">killed the game (-20)</span>' : '';
      const youTag = r.isMe ? '<span class="player-you">you</span>' : '';
      return '<div class="leader-row' + (r.isKiller ? ' is-killer' : '') + '">' +
        '<span class="leader-rank">' + (i+1) + '</span>' +
        '<span class="player-swatch" style="background:' + escapeHtml(r.color) + '"></span>' +
        '<span class="leader-name">' + medal + escapeHtml(r.name) + ' ' + youTag + ' ' + killerTag + '</span>' +
        '<span class="leader-points">' + r.points + ' pts</span>' +
      '</div>';
    }).join('');

    if (killerId) {
      const killer = rows.find(r => r.id === killerId);
      if (killer) {
        killerNote.textContent = killer.name + ' triggered game over and lost 20 points.';
      } else {
        killerNote.textContent = 'The player who triggered game over lost 20 points.';
      }
    } else {
      killerNote.textContent = '';
    }

    updatePlayAgainButton();
    gameOverlay.classList.remove('hidden');
  }

  function hideOverlay() {
    gameOverlay.classList.add('hidden');
  }

  function hideLevelBanner() {
    if (levelBanner) levelBanner.classList.add('hidden');
    const bw = boardCanvas ? boardCanvas.closest('.board-wrap') : null;
    if (bw) bw.classList.remove('level-paused');
  }

  function showKickedNotice(message) {
    kickedMessage.textContent = message || 'You were kicked from the lobby.';
    kickedNotice.classList.remove('hidden');
  }
  function hideKickedNotice() {
    kickedNotice.classList.add('hidden');
  }

  function updatePlayAgainButton() {
    const connected = players.filter(p => p.connected);
    const readyCount = connected.filter(p => p.ready).length;
    const total = connected.length;
    playAgainBtn.textContent = 'Play again ' + readyCount + '/' + total;
  }

  // ---------- Inputs ----------
  function bindUi() {
    roomPasswordToggle.addEventListener('change', () => {
      const on = !!roomPasswordToggle.checked;
      roomPasswordField.classList.toggle('hidden', !on);
      if (!on) roomPasswordInput.value = '';
      if (on) roomPasswordInput.focus();
    });

    createRoomBtn.addEventListener('click', () => {
      const name = (roomNameInput.value || '').trim();
      const usePw = !!roomPasswordToggle.checked;
      const password = usePw ? (roomPasswordInput.value || '').trim() : '';
      if (!name) { showHomeError('Room name is required.'); return; }
      if (name.length > 64) { showHomeError('Room name is too long.'); return; }
      if (usePw && !password) { showHomeError('Please enter a password, or turn off password protection.'); return; }
      showHomeError('');
      if (password) saveRoomPassword(name, password);
      send({ type: 'create_room', name, password: password || null });
    });

    roomNameInput.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') { e.preventDefault(); createRoomBtn.click(); }
    });
    roomPasswordInput.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') { e.preventDefault(); createRoomBtn.click(); }
    });

    leaveRoomBtn.addEventListener('click', () => {
      send({ type: 'leave_room' });
      currentRoom = null;
      phase = 'lobby';
      players = [];
      latestSnapshot = null;
      hideOverlay();
      clearRoomHash();
      syncView();
      renderPlayers();
    });

    function handleJoinRoomTarget(target) {
      const btn = target.closest('[data-join-room]');
      if (!btn) return;
      const name = btn.getAttribute('data-join-room');
      const needsPw = btn.getAttribute('data-has-password') === '1';
      let pw = getRoomPassword(name);
      if (needsPw && !pw) {
        pw = window.prompt('Enter password for room "' + name + '":') || '';
        if (!pw) return;
      }
      showHomeError('');
      requestJoinRoom(name, pw, true);
    }
    roomsListEl.addEventListener('click', (e) => {
      const del = e.target.closest('[data-delete-room]');
      if (del) {
        e.preventDefault();
        e.stopPropagation();
        const name = del.getAttribute('data-delete-room');
        if (name && confirm('Delete empty room "' + name + '"?')) {
          send({ type: 'delete_room', name });
        }
        return;
      }
      handleJoinRoomTarget(e.target);
    });
    roomsListEl.addEventListener('keydown', (e) => {
      if (e.key !== 'Enter' && e.key !== ' ') return;
      const row = e.target.closest('[data-join-room]');
      if (!row) return;
      e.preventDefault();
      handleJoinRoomTarget(row);
    });

    saveNameBtn.addEventListener('click', () => {
      const name = nameInput.value.trim();
      if (!name) return;
      localStorage.setItem('frentris_name', name);
      send({ type: 'set_name', name });
    });

    colorInput.addEventListener('input', () => {
      const color = colorInput.value;
      myColor = color;
      youColorSwatch.style.background = color;
      const me = players.find(p => p.id === myId);
      if (me) me.color = color;
      localStorage.setItem('frentris_color', color);
      send({ type: 'set_color', color });
      renderPlayers();
    });

    nameInput.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') {
        e.preventDefault();
        saveNameBtn.click();
        nameInput.blur();
      }
    });

    readyBtn.addEventListener('click', () => {
      const me = players.find(p => p.id === myId);
      const next = !(me && me.ready);
      send({ type: 'set_ready', ready: next });
      // optimistic
      if (me) { me.ready = next; if (next) me.watching = false; syncView(); renderPlayers(); }
    });

    watchBtn.addEventListener('click', () => {
      const me = players.find(p => p.id === myId);
      const next = !(me && me.watching);
      send({ type: 'set_watching', watching: next });
      // optimistic
      if (me) { me.watching = next; if (next) me.ready = false; syncView(); renderPlayers(); }
    });

    playAgainBtn.addEventListener('click', () => {
      ensureAudio();
      sfxReady();
      send({ type: 'play_again' });
    });

    backToLobbyBtn.addEventListener('click', () => {
      ensureAudio();
      send({ type: 'back_to_lobby' });
    });


    reconnectBtn.addEventListener('click', () => {
      hideKickedNotice();
      reconnectDelay = 800;
      connect();
    });

    document.addEventListener('click', (e) => {
      const btn = e.target.closest('[data-kick-id]');
      if (!btn) return;
      const targetId = btn.getAttribute('data-kick-id');
      if (targetId && phase === 'lobby') {
        send({ type: 'kick', target_id: targetId });
      }
    });

    const touchControls = document.getElementById('touchControls');
    touchControls.addEventListener('pointerdown', (e) => {
      const btn = e.target.closest('[data-action]');
      if (!btn) return;
      e.preventDefault();
      const action = btn.getAttribute('data-action');
      if (action && phase === 'playing') {
        ensureAudio();
        playInputSound(action);
        send({ type: 'input', action });
        if (optimisticInput(action)) {
          renderGame(latestSnapshot);
        }
      }
    });

    window.addEventListener('keydown', (e) => {
      if (phase !== 'playing') return;
      // don't capture when typing name
      const tag = (document.activeElement && document.activeElement.tagName) || '';
      if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'BUTTON') {
        // allow space on button? no, better ignore when focused on input
        if (tag === 'INPUT' || tag === 'TEXTAREA') return;
      }

      let action = null;
      if (e.key === 'ArrowLeft') action = 'left';
      else if (e.key === 'ArrowRight') action = 'right';
      else if (e.key === 'ArrowUp') action = 'rotate';
      else if (e.key === 'ArrowDown') action = 'soft_drop';
      else if (e.key === ' ' || e.code === 'Space') action = 'hard_drop';

      if (action) {
        e.preventDefault();
        ensureAudio();
        playInputSound(action);
        send({ type: 'input', action });
        if (optimisticInput(action)) {
          renderGame(latestSnapshot);
        }
      }
    });

    window.addEventListener('resize', () => {
      if (latestSnapshot) renderGame(latestSnapshot);
    });

    if (window.matchMedia) {
      const mq = window.matchMedia('(prefers-color-scheme: dark)');
      const handler = () => { if (latestSnapshot) renderGame(latestSnapshot); else renderPreview({ previews: {} }); };
      if (mq.addEventListener) mq.addEventListener('change', handler);
      else if (mq.addListener) mq.addListener(handler);
    }
  }

  let animReq = null;
  function animLoop() {
    animReq = requestAnimationFrame(animLoop);
    if (latestSnapshot && ((phase === 'playing' && bubbles && bubbles.length) || phase === 'ending')) {
      renderBoard(latestSnapshot);
    }
  }

  // ---------- Init ----------
  function init() {
    const saved = localStorage.getItem('frentris_name');
    if (saved) nameInput.value = saved;
    const savedColor = localStorage.getItem('frentris_color');
    if (savedColor && /^#[0-9a-fA-F]{6}$/.test(savedColor)) {
      colorInput.value = savedColor;
      youColorSwatch.style.background = savedColor;
      myColor = savedColor;
    }
    bindUi();
    renderPlayers();
    syncView();
    connect();
    // Draw empty preview
    renderPreview({ previews: {} });
    animLoop();
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init);
  } else {
    init();
  }
})();
