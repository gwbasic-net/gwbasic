10 REM A S D F G H J K are the white keys, W E T Y U the black ones
20 CLS : PRINT "Play with A W S E D F T G Y H U J K. Esc ends it."
30 K$ = "awsedftgyhujk"
40 A$ = INKEY$: IF A$ = "" THEN 40
50 IF A$ = CHR$(27) THEN END
60 N = INSTR(K$, A$): IF N = 0 THEN 40
70 PLAY "MB L8 N=N;": LOCATE 5, 1 + 5 * N: PRINT CHR$(14);: LOCATE 5, 1 + 5 * N: GOTO 40
