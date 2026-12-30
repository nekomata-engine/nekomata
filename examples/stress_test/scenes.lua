-- The scenes, in the order they run. To add one, write its file in
-- `scenes/`, list it here, and give it a column in docs/stress-test.md.
--
-- A scene is a table with
--   name        what the screen and the results call it
--   unit        what its load counts, in the plural: "sprites"
--   start_load  the load of its first step, one that any machine manages
--   cap         optional: the most load there is, such as the engine's own
--               limit
--   enter(data)           optional: called once, before the first set_load
--   set_load(data, load)  the load changed, up or down
--   holds_load(data)      optional: whether all of the load is still there.
--                         Only for a load that the engine may drop
--   update(data)          one frame of work. It isn't told how long the last
--                         frame took: every frame does the same work, however
--                         late it is
--   draw(data)            draws it, on a black screen and under the readout
--   exit(data)            optional: called once when the scene ends or is
--                         left early. It stops what would go on without it:
--                         voices, songs, the shader
--
-- `data` is the scene's own table, empty but for `data.rng`, a generator at
-- the fixed seed (rng.lua). Each time the scene runs it gets a new one, so it
-- needs no cleaning up. A scene keeps nothing anywhere else.
return {
  require("scenes.sprites"),
  require("scenes.shapes"),
  require("scenes.triangles"),
  require("scenes.text"),
  require("scenes.lua_work"),
  require("scenes.memory_churn"),
  require("scenes.voices"),
  require("scenes.shader"),
  require("scenes.mixed"),
}
