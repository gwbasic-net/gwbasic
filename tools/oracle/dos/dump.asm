; DUMP.COM: writes the 80x25 text screen (char, attribute) to SCREEN.BIN, mode and cursor first.
org 100h
  mov ah,0Fh
  int 10h
  mov [hd],al
  mov [hd+1],ah
  mov ah,3
  mov bh,0
  int 10h
  mov [hd+2],dx
  mov ah,3Ch
  xor cx,cx
  mov dx,name
  int 21h
  mov bx,ax
  mov ah,40h
  mov cx,4
  mov dx,hd
  int 21h
  mov ax,0B800h
  mov ds,ax
  mov ah,40h
  mov cx,16384
  xor dx,dx
  int 21h
  mov ax,4C00h
  int 21h
name db "SCREEN.BIN",0
hd db 0,0,0,0
