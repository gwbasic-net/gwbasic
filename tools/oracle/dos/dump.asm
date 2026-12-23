; DUMP.COM: writes the screens that KEYS.COM copied to SNAPS.BIN, and the 80x25 text screen (char, attribute) to SCREEN.BIN, mode and cursor first.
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
  xor ax,ax
  mov es,ax
  lds si,[es:180h]
  mov ax,ds
  or ax,si
  jz done
  mov cx,[si]
  jcxz done
  mov bp,[si+2]
  push ds
  push cs
  pop ds
  push cx
  mov ah,3Ch
  xor cx,cx
  mov dx,snaps
  int 21h
  mov bx,ax
  pop ax
  mov cx,4004
  mul cx
  mov cx,ax
  mov dx,bp
  pop ds
  mov ah,40h
  int 21h
done:
  mov ax,4C00h
  int 21h
name db "SCREEN.BIN",0
snaps db "SNAPS.BIN",0
hd db 0,0,0,0
