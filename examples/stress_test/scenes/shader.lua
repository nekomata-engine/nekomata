-- One unit of load: one more round of a fixed formula for every pixel, in a
-- post-process shader. The shader's loop ends at 50000 rounds, so that is the
-- cap.
--
-- Exactly: every pixel of the window that the game's picture covers, not only
-- as many as the game resolution has, starts with a point p: its place in the
-- picture, from (-1, -1) at the bottom left to (1, 1) at the top right. A round
-- turns p by a fixed angle, then pulls it towards a length of 1:
--   p = (0.8 * p.x - 0.6 * p.y, 0.6 * p.x + 0.8 * p.y)
--   p = p * (1.5 - 0.5 * (p.x * p.x + p.y * p.y))
-- in 32-bit floats: 9 multiplications and 4 additions or subtractions. After
-- the last round p becomes a dim color behind the readout, so each round shows
-- as a turn of the picture. shaders/rounds.fs is that shader, and
-- shaders/rounds_es.fs the same for the web and Android.
--
-- The limit depends on how many pixels the window has: compare it only
-- between screens of the same resolution.

local MAX_ROUNDS = 50000 -- MAX_ROUNDS in both files of the shader

local Shader = {
  name = "Shader",
  unit = "rounds per pixel",
  start_load = 8,
  cap = MAX_ROUNDS,
}

function Shader.enter()
  gfx.shader_set("rounds")
end

function Shader.set_load(data, load)
  data.rounds = load
end

function Shader.update() end

function Shader.draw(data)
  gfx.shader_uniform("u_rounds", data.rounds)
end

function Shader.exit()
  gfx.shader_set(nil)
end

return Shader
