-- press the banner whose text contains the given marker; never anything else
on run argv
  set marker to item 1 of argv
  repeat 60 times
    tell application "System Events" to tell process "NotificationCenter"
      if (count of windows) > 0 then
        try
          set bs to (every UI element of scroll area 1 of group 1 of group 1 of window 1)
          repeat with b in bs
            set txt to ""
            repeat with t in (static texts of b)
              set txt to txt & (value of t) & " | "
            end repeat
            if txt contains marker then
              perform action "AXPress" of b
              return "pressed: " & txt
            end if
          end repeat
        end try
      end if
    end tell
    delay 0.1
  end repeat
  return "not found"
end run
