-- Makes `list` hold `count` items: adds what `new_item(i)` gives for each
-- place `i` that is missing, or takes items off the end.
return function(list, count, new_item)
  for i = #list + 1, count do
    list[i] = new_item(i)
  end
  for i = #list, count + 1, -1 do
    list[i] = nil
  end
end
