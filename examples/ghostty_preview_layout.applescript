on run argv
	set repoRoot to item 1 of argv
	set aiName to item 2 of argv
	set previewURL to "http://127.0.0.1:8765/web/"

	tell application "Ghostty"
		activate

		set cfg to new surface configuration
		set initial working directory of cfg to repoRoot

		set mainWindow to new window with configuration cfg
		set leftTerminal to terminal 1 of selected tab of mainWindow
		set rightTerminal to split leftTerminal direction right with configuration cfg

		input text "./bin/start-preview" to leftTerminal
		send key "enter" to leftTerminal

		input text "./bin/" & aiName & "-live" to rightTerminal
		send key "enter" to rightTerminal
	end tell

	do shell script "open " & quoted form of previewURL
end run
