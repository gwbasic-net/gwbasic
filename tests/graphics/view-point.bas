10 KEY OFF:ON ERROR GOTO 90:OPEN "O",1,"R.TXT":SCREEN 2
20 READ A$:IF A$="*" THEN CLOSE:SYSTEM
30 VIEW:CLS:PRINT#1,A$;:FOR I=1 TO LEN(A$):ON INSTR("abcdefghvC",MID$(A$,I,1)) GOSUB 101,102,103,104,105,106,107,108,109,110
35 PRINT#1,POINT(0);POINT(1);:NEXT
40 PSET (5,6),1:PRINT#1,POINT(0);POINT(1);POINT(5,6);:DRAW "BM45,60R3":PRINT#1,POINT(0);POINT(1):GOTO 20
90 RESUME NEXT
101 VIEW (10,20)-(51,61):RETURN
102 VIEW SCREEN (30,40)-(81,91):RETURN
103 VIEW (12,22)-(53,63),1:RETURN
104 VIEW SCREEN (32,42)-(83,93),1,1:RETURN
105 VIEW (14,24)-(55,65),7:RETURN
106 VIEW SCREEN (34,44)-(85,95),7:RETURN
107 VIEW (16,26)-(57,67),0,7:RETURN
108 VIEW SCREEN (36,46)-(87,97),0,7:RETURN
109 VIEW:RETURN
110 CLS:RETURN
200 DATA a,b,c,d,e,f,g,h,v,C,aa,ab,ac,ad,ae,af,ag,ah,av,aC
201 DATA ba,bb,bc,bd,be,bf,bg,bh,bv,bC,ca,cb,cc,cd,ce,cf,cg,ch,cv,cC
202 DATA da,db,dc,dd,de,df,dg,dh,dv,dC,ea,eb,ec,ed,ee,ef,eg,eh,ev,eC
203 DATA fa,fb,fc,fd,fe,ff,fg,fh,fv,fC,ga,gb,gc,gd,ge,gf,gg,gh,gv,gC
204 DATA ha,hb,hc,hd,he,hf,hg,hh,hv,hC,va,vb,vc,vd,ve,vf,vg,vh,vv,vC
205 DATA Ca,Cb,Cc,Cd,Ce,Cf,Cg,Ch,Cv,CC,bdh,fvc,vgh,vcb,hvc,age,cgb,bca,fah,hhC
206 DATA ega,evd,ggh,dvv,vah,cbe,aCg,eCC,acC,Cbe,vff,dCC,eed,gcc,hva,hvf,aac,hbc,efg,chc
207 DATA hdv,CCg,cde,gaf,bae,Ccd,dcf,adb,acc,acg,ggf,ffe,aaC,Cac,dCa,hac,ccb,edc,hed,Cvb
208 DATA fea,cch,CCf,eev,CCb,fgg,cdv,dfd,cdg,gCd,cce,CCa,eha,cCg,Cgb,ecg,vfh,fgC,gfh,bac
209 DATA bCa,gee,heb,vva,dad,bcd,hga,dea,Cbh,CgC,hcv,fbc,Cfc,fbC,veC,gvg,bCe,dba,cCa,gab
210 DATA Cad,fbb,vgg,fbh,eac,gad,vhd,adf,eCb,cev,hgb,vbg,ebd,ece,gva,bhh,dhf,fgb,hbC,hCe
211 DATA gCa,hff,dvd,avv,eeC,ghC,fca,bba,hCh,bgh,fdd,vga,Caf,dhC,fab,hfa,ada,eva,aee,dbf
212 DATA hca,vgv,gcC,gah,fCc,ead,ggc,bhe,bhc,fbe,cdc,abc,hvC,cae,ffc,vCc,cdh,ebe,fcg,dfc
900 DATA *
