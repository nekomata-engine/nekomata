local Expect = {}

function Expect.equal(got, wanted, what)
  if got ~= wanted then
    error(("%s is %s, not %s"):format(what or "it", tostring(got), tostring(wanted)), 2)
  end
end

return Expect
