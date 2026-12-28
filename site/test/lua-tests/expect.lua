local Expect = {}

function Expect.equal(got, wanted, what)
  if got ~= wanted then
    error(("%s is %s, not %s"):format(what or "it", tostring(got), tostring(wanted)), 2)
  end
end

function Expect.contains(text, part, what)
  if not tostring(text):find(part, 1, true) then
    error(("%s is %q, without %q"):format(what or "it", tostring(text), part), 2)
  end
end

return Expect
