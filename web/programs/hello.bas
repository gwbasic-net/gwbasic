10 REM Your first program. Type LIST to see it, change a line, and RUN it again.
20 CLS
30 INPUT "What is your name"; N$
40 FOR C = 9 TO 15
50 COLOR C: PRINT TAB(C); "Hello, "; N$; "!"
60 NEXT C
70 COLOR 7
