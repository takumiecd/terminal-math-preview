on run argv
	set repoRoot to item 1 of argv
	set aiName to item 2 of argv

	tell application "Ghostty"
		activate

		set cfg to new surface configuration
		set initial working directory of cfg to repoRoot

		set mainWindow to new window with configuration cfg
		set mainTerminal to terminal 1 of selected tab of mainWindow

		input text "./bin/" & aiName & "-sidecar" to mainTerminal
		send key "enter" to mainTerminal
	end tell
end run
