-- leaderboard.lua: an online top 10, with the server of
-- https://github.com/nekomata-engine/leaderboard. The server only takes games
-- that it lists: its README says how to add yours, and what a run can score.
--
-- 1. Set it up at the top of main.lua. `game_id` is the one in `_config`, which
--    also needs `network = true`. Raise `rules` when scoring changes: scores
--    made under other rules are never mixed.
--
--      Leaderboard = require("leaderboard")
--      Leaderboard.setup({
--        server = "wss://leaderboard.nekomata-engine.workers.dev",
--        game_id = "com.example.game",
--        rules = 1,
--      })
--
-- 2. Keep its state in State, so it survives live reload, and what it gives you
--    in your save. Update it every frame. It only connects while the last
--    argument is true, so you can keep it quiet during play.
--
--      local function save()
--        neko.save({ leaderboard = Leaderboard.to_save(State.board) })
--      end
--
--      function _init()
--        local saved = neko.load() or {}
--        State = { scene = "title", board = Leaderboard.new(saved.leaderboard) }
--      end
--
--      function _update(dt)
--        local changed = Leaderboard.update(State.board, dt, State.scene ~= "play")
--        if changed then save() end
--      end
--
-- 3. Ask the player once if their scores can go online. Until they say yes,
--    nothing about them is sent.
--
--      if State.board.player.posting == nil then ... end -- not asked yet
--      Leaderboard.sign(State.board, "NEK") -- yes, or other letters later
--      Leaderboard.leave(State.board)       -- no, or no longer
--
--    `new_picker`, `turn`, `move`, `confirm` and `word` are for choosing the
--    letters. When `needs_letters` is true, the server refused them: ask for
--    others.
--
-- 4. Post each run when it ends. The best one is kept until the server has taken
--    it or refused it for good.
--
--      Leaderboard.post(State.board, { score = 1200, seconds = 95 })
--
--    A game with waves adds `start_wave` and `wave`, the one reached.
--
--    The server can also check scores, by playing a recording of the run again.
--    For that, add `version`, your game's own, to the setup, and to each run a
--    `recording`: text that your replay script can read. The server's README
--    says what your game needs: "Check scores by replaying them".
--
-- 5. Call `want_list` in each frame that shows the top 10, and draw
--    `State.board.list`. The fields you can read are described at `Board`.
--
-- The player's id works as a password. Never draw, print or log it.

local Leaderboard = {}

---@class Leaderboard.Settings
---@field server string the server's address, without the game id
---@field game_id string
---@field rules integer the rules version, from 1 up
---@field version? string the game's own version, which goes with each recording
---@field connect? fun(url: string): Nekomata.Connection `net.connect` without it

---@class Leaderboard.Board what the library knows. Read it, and change it only through the functions.
---@field player Leaderboard.Player
---@field unsent? Leaderboard.Run the best run that the server has neither taken nor refused for good
---@field list? Leaderboard.List the last list that arrived
---@field fresh boolean the list is up to date: false after a restart, and when it couldn't be renewed
---@field posted? Leaderboard.Place the player's place, once the last run has been posted. nil while a run waits
---@field failed boolean the last connection that ended did so without an answer, or never opened
---@field phase "idle"|"connecting"|"asking"|"closing"
---@field pause number seconds until it can connect again
---@field patience number seconds that the server still has to answer
---@field hurried boolean there's something new to send, which doesn't wait for the pause
---@field wants_list boolean
---@field changed boolean there's something new to save
---@field connection? Nekomata.Connection
---@field sent? table the message that waits for its answer

---@class Leaderboard.Player
---@field posting? boolean nil: not asked yet, true: yes, false: no
---@field letters? string the three letters they sign with
---@field id? string never show it
---@field refused table<integer, string> letters that the server refused
---@field waiting? "letters"|"remove" what the server doesn't know yet: other letters, or that the entry must go

---@class Leaderboard.Run
---@field score number
---@field seconds number how long it took
---@field start_wave? integer 1 without it
---@field wave? integer the wave reached, 1 without it
---@field recording? string how the run was played, for a game whose scores are checked with replays
---@field version? string of the game that made the recording, set by the library
---@field rules? integer set by the library

---@class Leaderboard.List
---@field entries Leaderboard.Entry[] the best ten at most, best first
---@field own? Leaderboard.Place the player's own, in the top 10 or below it
---@field date integer when it arrived, as `os.time()` gives it
---@field rules integer

---@class Leaderboard.Entry
---@field rank integer
---@field letters string
---@field score integer

---@class Leaderboard.Place
---@field rank integer
---@field score integer their best

---@class Leaderboard.Picker
---@field letters string[]
---@field slot integer the letter that turns, from 1 to 3, or Leaderboard.OK. A game with touch or a mouse can set it

local TOP = 10
local PAUSE, PATIENCE = 30, 15 -- seconds
local MAX_WHOLE = 2 ^ 53 - 1 -- the largest whole number the server reads

local LETTERS = "^[A-Z][A-Z][A-Z]$"
local LETTER_COUNT = 3
local FIRST_LETTER, ALPHABET = ("A"):byte(), 26
local ID_BYTES = 16
local ID = "^" .. ("[0-9a-f]"):rep(2 * ID_BYTES) .. "$"

---@type Leaderboard.Settings
local settings

-- -- Reading what can't be trusted: the save, and the server's answers.

local function table_or_empty(value)
  return type(value) == "table" and value or {}
end

local function text_like(value, pattern)
  return type(value) == "string" and value:match(pattern) or nil
end

-- A whole number from `least` up, or nil.
local function whole(value, least)
  if type(value) ~= "number" or value ~= math.floor(value) then return nil end
  return value >= least and value <= MAX_WHOLE and math.floor(value) or nil
end

local function is_text(value)
  return type(value) == "string" and value ~= ""
end

local function read_run(raw)
  raw = table_or_empty(raw)
  local score, seconds = whole(raw.score, 1), raw.seconds
  local start_wave, wave = whole(raw.start_wave or 1, 1), whole(raw.wave or 1, 1)
  if not (score and start_wave and wave and wave >= start_wave) then return nil end
  if type(seconds) ~= "number" or not (seconds >= 0 and seconds < math.huge) then return nil end
  local run = { score = score, seconds = seconds, start_wave = start_wave, wave = wave, rules = raw.rules }
  if raw.recording ~= nil then
    if not (is_text(raw.recording) and is_text(raw.version)) then return nil end
    run.recording, run.version = raw.recording, raw.version
  end
  return run
end

local function read_place(raw)
  raw = table_or_empty(raw)
  local rank, score = whole(raw.rank, 1), whole(raw.score, 1)
  return rank and score and { rank = rank, score = score } or nil
end

local function read_entry(raw)
  local entry, letters = read_place(raw), text_like(table_or_empty(raw).letters, LETTERS)
  if not (entry and letters) then return nil end
  entry.letters = letters
  return entry
end

local function read_list(raw)
  raw = table_or_empty(raw)
  local date = whole(raw.date, 0)
  if not date then return nil end
  local list = { entries = {}, own = read_place(raw.own), date = date, rules = raw.rules }
  for _, found in ipairs(table_or_empty(raw.entries)) do
    local entry = read_entry(found)
    if entry and #list.entries < TOP then table.insert(list.entries, entry) end
  end
  return list
end

-- Without an id and letters, a yes doesn't count: the game asks again.
local function read_player(raw)
  raw = table_or_empty(raw)
  local id, letters = text_like(raw.id, ID), text_like(raw.letters, LETTERS)
  local player = { id = id, letters = letters, refused = {} }
  if raw.posting == false or raw.posting == true and id and letters then player.posting = raw.posting end
  if id and (raw.waiting == "remove" or raw.waiting == "letters" and player.posting) then
    player.waiting = raw.waiting
  end
  for _, refused in ipairs(table_or_empty(raw.refused)) do
    if text_like(refused, LETTERS) then table.insert(player.refused, refused) end
  end
  return player
end

local function split(line)
  local fields = {}
  for field in (line .. "\t"):gmatch("([^\t]*)\t") do table.insert(fields, field) end
  return fields
end

-- What each kind of line adds to an answer. Other kinds are for later versions.
local READ_LINE = {
  entry = function(answer, fields)
    table.insert(answer.list.entries, { rank = tonumber(fields[2]), letters = fields[3], score = tonumber(fields[4]) })
  end,
  own = function(answer, fields)
    answer.list.own = { rank = tonumber(fields[2]), score = tonumber(fields[3]) }
  end,
  removed = function(answer) answer.removed = true end,
}

-- An answer has a `list`, and `removed` for a removal, or the reason in
-- `refused`. A text that is neither gives nil.
local function read_answer(text, rules)
  local answer
  for line in text:gmatch("[^\n]+") do
    local fields = split(line)
    if answer then
      if READ_LINE[fields[1]] then READ_LINE[fields[1]](answer, fields) end
    elseif fields[1] == "refused" and fields[2] then
      return { refused = fields[2] }
    elseif fields[1] == "list" then
      answer = { list = { entries = {}, date = os.time(), rules = rules } }
    else
      return nil
    end
  end
  if answer then answer.list = read_list(answer.list) end
  return answer
end

-- -- The player.

-- Lua's random numbers follow from the seed, which a game may have set. Where
-- the system gives no random bytes, the time and a table's address help.
local function new_id()
  local file = io.open("/dev/urandom", "rb")
  local bytes = file and file:read(ID_BYTES) or ""
  if file then file:close() end
  local extra = ("%s %.0f %.9f"):format(tostring({}), os.time(), os.clock())
  local digits = {}
  for i = 1, ID_BYTES do
    local byte = bytes:byte(i) or math.random(0, 255)
    for at = i, #extra, ID_BYTES do byte = byte + extra:byte(at) end
    digits[i] = ("%02x"):format(byte % 256)
  end
  return table.concat(digits)
end

local function are_refused(player, letters)
  for _, refused in ipairs(player.refused) do
    if refused == letters then return true end
  end
  return false
end

local function can_post(player)
  return player.posting == true and not are_refused(player, player.letters)
end

-- Something new to save, and to send without waiting for the pause.
local function note_change(board)
  board.changed, board.hurried = true, true
end

-- Drops what was made under other rules.
local function drop_old_rules(board)
  for _, name in ipairs({ "unsent", "list" }) do
    if board[name] and board[name].rules ~= settings.rules then
      board[name], board.changed = nil, true
      if name == "list" then board.fresh = false end
    end
  end
end

-- -- The connection.

-- The next message to send, or nil. A removal goes first: it would delete what
-- was posted before it. Other letters go after the run whose entry they change.
local function next_message(board)
  local player, unsent = board.player, board.unsent
  if player.waiting == "remove" then return { type = "remove", player = player.id } end
  if can_post(player) then
    if unsent then
      return {
        type = "post", player = player.id, letters = player.letters, score = unsent.score,
        start_wave = unsent.start_wave, wave = unsent.wave, seconds = unsent.seconds,
        recording = unsent.recording, version = unsent.version,
      }
    end
    if player.waiting == "letters" then
      return { type = "letters", player = player.id, letters = player.letters }
    end
  end
  if board.wants_list then return { type = "list", player = player.posting and player.id or nil } end
end

local function finish(board, has_failed)
  board.phase, board.sent, board.failed = "closing", nil, has_failed
  board.connection:close()
end

local function ask_next(board)
  drop_old_rules(board)
  local message = next_message(board)
  if not message then return finish(board, false) end
  message.rules = settings.rules
  board.phase, board.sent = "asking", message
  board.patience, board.hurried = PATIENCE, false
  board.connection:send(neko.to_json(message))
end

-- Whether the message is dealt with. A removal is once the server says so.
local function is_final(sent, answer)
  if answer.refused == "too-often" then return false end
  return sent.type ~= "remove" or answer.removed == true
end

-- Whether what the player wants of the server is still what `sent` says.
local function is_current_change(player, sent)
  if sent.type ~= player.waiting then return false end
  return sent.type == "remove" or sent.letters == player.letters
end

-- What an answer changes. The player may have changed something since the
-- message was sent, which has to stay.
local function settle(board, sent, answer)
  local player, unsent = board.player, board.unsent
  local is_leaving = player.waiting == "remove"
  if answer.refused == "letters" and sent.letters then
    if not are_refused(player, sent.letters) then table.insert(player.refused, sent.letters) end
  elseif sent.type == "post" and not is_leaving and sent.rules == settings.rules then
    if unsent and unsent.score <= sent.score then board.unsent = nil end
    if not board.unsent then board.posted = answer.list and answer.list.own end
  end
  if is_current_change(player, sent) then player.waiting = nil end
end

local function receive(board, text)
  if board.phase ~= "asking" then return end
  local sent = board.sent
  local answer = read_answer(text, sent.rules)
  if sent.type == "list" then board.fresh = false end
  if not answer then return finish(board, true) end
  if not is_final(sent, answer) then return finish(board, false) end
  if answer.list then
    -- The place of someone who has left meanwhile isn't theirs any more
    if not board.player.posting or board.player.waiting == "remove" then answer.list.own = nil end
    board.list, board.fresh = answer.list, true
  end
  settle(board, sent, answer)
  if answer.list or sent.type == "list" then board.wants_list = false end
  board.changed = true
  ask_next(board)
end

local function connect(board)
  board.connection = (settings.connect or net.connect)(settings.server .. "/" .. settings.game_id)
  board.phase, board.patience, board.hurried = "connecting", PATIENCE, false
end

local function read_events(board)
  for event in board.connection:events() do
    if event.type == "open" and board.phase == "connecting" then
      ask_next(board)
    elseif event.type == "message" then
      receive(board, event.data)
    elseif event.type == "close" then
      if board.phase ~= "closing" then board.failed = true end
      if board.failed then board.fresh = false end
      board.phase, board.pause = "idle", PAUSE
      board.connection, board.sent = nil, nil
      return
    end
  end
end

-- -- What a game calls.

-- Call it at the top of main.lua, where a live reload runs it again.
---@param given Leaderboard.Settings
function Leaderboard.setup(given)
  assert(type(given.server) == "string", "setup needs `server`, the server's address")
  assert(type(given.game_id) == "string", "setup needs `game_id`, as in _config")
  assert(whole(given.rules, 1), "setup needs `rules`, a whole number from 1 up")
  assert(given.version == nil or is_text(given.version), "`version` must be text, such as \"1.0.0\"")
  assert(not given.connect or type(given.connect) == "function", "`connect` must be a function")
  settings = given
end

-- The state to keep in State. `saved` is what `to_save` gave, or nil. What's
-- damaged in it is dropped, and so is a run or a list from other rules.
---@param saved any
---@return Leaderboard.Board
function Leaderboard.new(saved)
  assert(settings, "call Leaderboard.setup first")
  local raw = table_or_empty(saved)
  local board = {
    player = read_player(raw.player), unsent = read_run(raw.unsent), list = read_list(raw.list),
    phase = "idle", pause = 0, patience = 0, hurried = false, wants_list = false,
    fresh = false, failed = false, changed = false,
  }
  drop_old_rules(board)
  return board
end

-- A plain table for `neko.save`. It holds the player's id.
---@param board Leaderboard.Board
---@return table
function Leaderboard.to_save(board)
  return { player = board.player, unsent = board.unsent, list = board.list }
end

-- Call it every frame. It opens a connection only while `may_connect` is true,
-- and always finishes one that's open. Returns true when there's something new
-- to save.
---@param board Leaderboard.Board
---@param dt number
---@param may_connect boolean
---@return boolean changed
function Leaderboard.update(board, dt, may_connect)
  drop_old_rules(board)
  if board.phase == "idle" then
    board.pause = math.max(0, board.pause - dt)
    local message = next_message(board)
    -- The list is nothing new to send, so it waits for the pause
    local is_due = message and (board.pause == 0 or board.hurried and message.type ~= "list")
    if is_due and may_connect then connect(board) else board.wants_list = false end
  else
    read_events(board)
    board.patience = board.patience - dt
    if board.patience <= 0 and board.phase ~= "closing" and board.phase ~= "idle" then finish(board, true) end
  end
  local changed = board.changed
  board.changed = false
  return changed
end

-- Asks for the top 10, and again after each pause. Call it in every frame that
-- shows the list.
---@param board Leaderboard.Board
function Leaderboard.want_list(board)
  if board.phase == "idle" and board.pause == 0 then board.wants_list = true end
end

-- A run ended. It's kept if it's better than the one that waits, also before
-- the player has said yes. A run without points is ignored.
---@param board Leaderboard.Board
---@param run Leaderboard.Run
function Leaderboard.post(board, run)
  assert(type(run.score) == "number" and type(run.seconds) == "number", "a run needs `score` and `seconds`")
  assert(run.recording == nil or is_text(run.recording), "a `recording` must be text")
  assert(run.recording == nil or settings.version, "a run with a `recording` needs `version` in the setup")
  board.posted = nil
  if run.score < 1 then return end
  local kept = read_run({
    score = math.floor(run.score), seconds = run.seconds, start_wave = run.start_wave, wave = run.wave,
    rules = settings.rules, recording = run.recording, version = settings.version,
  })
  assert(kept, "a run needs a `score` and `seconds` that can be right, and a `wave` from `start_wave` up")
  drop_old_rules(board)
  if board.unsent and board.unsent.score >= kept.score then return end
  board.unsent = kept
  note_change(board)
end

-- The player says yes, or changes their letters. Returns false, and changes
-- nothing, for letters that the server has refused.
---@param board Leaderboard.Board
---@param letters string three from A to Z
---@return boolean signed
function Leaderboard.sign(board, letters)
  assert(text_like(letters, LETTERS), "sign with three letters from A to Z")
  local player = board.player
  if are_refused(player, letters) then return false end
  -- With an id and no answer, the save was damaged: there may be an entry
  local may_have_entry = player.id and player.posting ~= false
  if may_have_entry and letters ~= player.letters then player.waiting = player.waiting or "letters" end
  player.id = player.id or new_id()
  player.posting, player.letters = true, letters
  note_change(board)
  return true
end

-- The player says no, or stops. Their entry is removed and the unsent run
-- dropped.
---@param board Leaderboard.Board
function Leaderboard.leave(board)
  local player = board.player
  player.posting = false
  if player.id then player.waiting = "remove" end
  board.unsent, board.posted = nil, nil
  if board.list then board.list.own = nil end
  note_change(board)
end

-- Whether the server refused the letters of a player who posts. Their run
-- waits until they sign with others.
---@param board Leaderboard.Board
---@return boolean
function Leaderboard.needs_letters(board)
  return board.player.posting == true and are_refused(board.player, board.player.letters)
end

-- -- The letter picker: plain tables again.

Leaderboard.OK = LETTER_COUNT + 1 -- the slot after the letters

---@param letters? string to start from, "AAA" without it
---@return Leaderboard.Picker
function Leaderboard.new_picker(letters)
  local picker = { letters = {}, slot = 1 }
  for letter in (letters or "AAA"):gmatch(".") do table.insert(picker.letters, letter) end
  return picker
end

-- Turns the letter in the picker's slot: 1 for the next one, -1 for the one
-- before. A comes after Z.
---@param picker Leaderboard.Picker
---@param by integer
function Leaderboard.turn(picker, by)
  local letter = picker.letters[picker.slot]
  if not letter then return end
  picker.letters[picker.slot] = string.char(FIRST_LETTER + (letter:byte() - FIRST_LETTER + by) % ALPHABET)
end

-- Moves between the letters and OK.
---@param picker Leaderboard.Picker
---@param by integer
function Leaderboard.move(picker, by)
  picker.slot = math.max(1, math.min(picker.slot + by, Leaderboard.OK))
end

-- Goes on to the next slot. On OK, it returns the letters.
---@param picker Leaderboard.Picker
---@return string?
function Leaderboard.confirm(picker)
  if picker.slot == Leaderboard.OK then return Leaderboard.word(picker) end
  Leaderboard.move(picker, 1)
end

---@param picker Leaderboard.Picker
---@return string
function Leaderboard.word(picker)
  return table.concat(picker.letters)
end

return Leaderboard
