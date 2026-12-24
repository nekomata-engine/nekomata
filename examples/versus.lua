-- Versus: two players on one machine, first to five points.
--
--   Any two devices (two gamepads, or a gamepad and the keyboard)
--   Join           : press any action
--   UP / DOWN      : move your paddle
--   BTN1 (J / A)   : back to the join screen once someone has won
--
-- A device joins as the lowest free player number the first time it
-- presses an action. `input.clear_players()` frees the numbers as the
-- join screen opens, so whoever worked the menus before isn't stuck with
-- one. After that every input call takes the player as its last
-- argument, and each paddle keeps its own number.
--
-- A gamepad that disconnects frees its player number. `input.joined`
-- tells, and this game waits for the player to come back.

local WIN_SCORE = 5
local PADDLE_W, PADDLE_H = 4, 28
local PADDLE_SPEED = 130 -- px/s
local BALL_SIZE = 4
local BALL_SPEED = 110 -- px/s at the serve
local SPEED_UP = 1.06 -- per paddle hit
-- Any faster and at 30 fps the ball could jump over a paddle in one frame.
local MAX_SPEED = 240
local MARGIN = 10
local COLORS = { gfx.COLOR_BLUE, gfx.COLOR_RED }

function _config()
  return { name = "versus" }
end

-- Puts the ball in the middle, heading for player `to`.
local function serve(to)
  State.ball = {
    x = neko.GAME_W / 2,
    y = neko.GAME_H / 2,
    vx = to == 1 and -BALL_SPEED or BALL_SPEED,
    vy = (math.random() - 0.5) * BALL_SPEED,
  }
end

local function open_join_screen()
  input.clear_players()
  State.scene = "join"
end

local function start_match()
  State.paddles = {}
  for player = 1, 2 do
    State.paddles[player] = {
      player = player,
      x = player == 1 and MARGIN or neko.GAME_W - MARGIN - PADDLE_W,
      y = (neko.GAME_H - PADDLE_H) / 2,
      score = 0,
    }
  end
  State.scene = "play"
  serve(math.random(2))
end

function _init()
  State = {}
  open_join_screen()
end

local function update_paddle(paddle, dt)
  local dir = 0
  if input.held(input.UP, paddle.player) then dir = dir - 1 end
  if input.held(input.DOWN, paddle.player) then dir = dir + 1 end
  paddle.y = util.clamp(paddle.y + dir * PADDLE_SPEED * dt, 0, neko.GAME_H - PADDLE_H)
end

-- Sends the ball back if it reached `paddle`, at an angle set by where
-- it hit.
local function bounce_off(paddle)
  local ball = State.ball
  local toward = paddle.player == 1 and ball.vx < 0 or paddle.player == 2 and ball.vx > 0
  local hit = toward and util.rect_overlap(
    { x = ball.x, y = ball.y, w = BALL_SIZE, h = BALL_SIZE },
    { x = paddle.x, y = paddle.y, w = PADDLE_W, h = PADDLE_H })
  if not hit then return end
  local off_centre = (ball.y + BALL_SIZE / 2 - paddle.y) / PADDLE_H - 0.5
  ball.vx = util.clamp(-ball.vx * SPEED_UP, -MAX_SPEED, MAX_SPEED)
  ball.vy = off_centre * 2 * BALL_SPEED
end

local function score_for(player)
  local paddle = State.paddles[player]
  paddle.score = paddle.score + 1
  if paddle.score == WIN_SCORE then
    State.winner = player
    State.scene = "won"
  else
    serve(3 - player)
  end
end

local function update_match(dt)
  local ball = State.ball
  ball.x = ball.x + ball.vx * dt
  ball.y = ball.y + ball.vy * dt
  if ball.y < 0 or ball.y > neko.GAME_H - BALL_SIZE then
    ball.y = util.clamp(ball.y, 0, neko.GAME_H - BALL_SIZE)
    ball.vy = -ball.vy
  end
  for _, paddle in ipairs(State.paddles) do
    update_paddle(paddle, dt)
    bounce_off(paddle)
  end
  if ball.x < -BALL_SIZE then
    score_for(2)
  elseif ball.x > neko.GAME_W then
    score_for(1)
  end
end

local function everyone_is_here()
  return input.joined(1) and input.joined(2)
end

function _update(dt)
  if State.scene == "join" then
    if everyone_is_here() then start_match() end
  elseif State.scene == "play" then
    if everyone_is_here() then update_match(dt) end
  elseif input.pressed(input.BTN1) then -- no player: either one can
    open_join_screen()
  end
end

local function draw_centred(text, y, color)
  local w = neko.measure_text(text)
  gfx.text(text, util.round((neko.GAME_W - w) / 2), y, color)
end

-- One line per player: who is in, and on what.
local function draw_players(y)
  for player = 1, 2 do
    local status = "press any button"
    if input.joined(player) then
      status = "ready (" .. input.last_source(player) .. ")"
    end
    draw_centred("Player " .. player .. ": " .. status, y + player * 14, COLORS[player])
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  if State.scene == "join" then
    draw_centred("VERSUS", 40, gfx.COLOR_WHITE)
    draw_players(60)
    return
  end

  for _, paddle in ipairs(State.paddles) do
    local color = COLORS[paddle.player]
    gfx.rect_fill(paddle.x, util.round(paddle.y), PADDLE_W, PADDLE_H, color)
    local side = paddle.player == 1 and -30 or 24
    gfx.text(tostring(paddle.score), neko.GAME_W / 2 + side, 8, color)
  end
  if State.scene == "won" then
    draw_centred("Player " .. State.winner .. " wins!", 60, COLORS[State.winner])
    local button = input.mapping_for(input.BTN1, State.winner) or "BTN1"
    draw_centred(button .. ": play again", 80, gfx.COLOR_WHITE)
    return
  end

  local ball = State.ball
  gfx.rect_fill(util.round(ball.x), util.round(ball.y), BALL_SIZE, BALL_SIZE, gfx.COLOR_WHITE)
  if not everyone_is_here() then
    draw_centred("Waiting for a player", 50, gfx.COLOR_WHITE)
    draw_players(60)
  end
end
