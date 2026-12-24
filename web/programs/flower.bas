10 REM Lines in the sixteen colors of SCREEN 9, 640 by 350 points
20 KEY OFF: SCREEN 9: CLS
30 PI = 3.141593
40 FOR K = 2 TO 9
50 C = K + 6: PSET (320 + 160 * 1.35, 175), C
60 FOR A = 0 TO 2 * PI + .02 STEP .02
70 R = 95 + 65 * COS(K * A)
80 LINE -(320 + R * COS(A) * 1.35, 175 + R * SIN(A)), C
90 NEXT A
100 T = TIMER: WHILE ABS(TIMER - T) < .7: WEND
110 IF K < 9 THEN CLS
120 NEXT K
130 LOCATE 25, 1: PRINT "Any key for the text screen";
140 A$ = INPUT$(1): SCREEN 0: WIDTH 80: KEY ON
