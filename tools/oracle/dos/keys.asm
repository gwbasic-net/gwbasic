; KEYS.COM: resident. Feeds KEYS.TXT to INT 16h callers as if typed.
; Waits a little after each Enter so the program runs before the next line arrives.
org 100h
jmp install
old dd 0
pos dw buf
end_ dw buf
tick dw 0
handler:
  sti
  test ah,0EFh
  jz .read
  cmp ah,1
  je .stat
  cmp ah,11h
  je .stat
  cmp ah,2
  je .shift
  cmp ah,12h
  je .shift
  jmp far [cs:old]
.shift:
  xor ax,ax
  iret
.ready:            ; ZF=0 and AL=key when one may be delivered
  push ds
  push si
  push cs
  pop ds
  mov si,[pos]
  cmp si,[end_]
  jae .none
  push ax
  push ds
  xor ax,ax
  mov ds,ax
  mov ax,[46Ch]
  pop ds
  sub ax,[tick]
  cmp ax,DELAY
  pop ax
  jb .none
  mov al,[si]
  or si,si
  pop si
  pop ds
  ret
.none:
  xor si,si
  pop si
  pop ds
  ret
.scan:             ; AH = scan code, extended keys are written as 0 then the code
  mov ah,1Eh
  cmp al,13
  jne .s1
  mov ah,1Ch
.s1:
  cmp al,27
  jne .s2
  mov ah,1
.s2:
  cmp al,8
  jne .s3
  mov ah,0Eh
.s3:
  cmp al,0
  jne .s4
  push ds
  push si
  push cs
  pop ds
  mov si,[pos]
  mov ah,[si+1]
  pop si
  pop ds
.s4:
  ret
.stat:
  call .ready
  jz .nokey
  call .scan
  push bp
  mov bp,sp
  and word [bp+6],0FFBFh
  pop bp
  iret
.nokey:
  push bp
  mov bp,sp
  or word [bp+6],40h
  pop bp
  iret
.read:
  call .ready
  jz .read
  call .scan
  push ds
  push cs
  pop ds
  inc word [pos]
  cmp al,0
  jne .r1
  inc word [pos]
.r1:
  cmp al,13
  jne .r2
  push ax
  push ds
  xor ax,ax
  mov ds,ax
  mov ax,[46Ch]
  pop ds
  mov [tick],ax
  pop ax
.r2:
  pop ds
  iret
buf:
install:
  mov ax,3D00h
  mov dx,name
  int 21h
  jc fail
  mov bx,ax
  mov ah,3Fh
  mov cx,20000
  mov dx,bufx
  int 21h
  mov cx,ax
  mov ax,3516h
  int 21h
  mov [old],bx
  mov [old+2],es
  push cs
  pop es
  mov ax,2516h
  mov dx,handler
  int 21h
  mov ax,bufx
  mov [pos],ax
  add ax,cx
  mov [end_],ax
  mov dx,ax
  add dx,15
  shr dx,4
  mov ax,3100h
  int 21h
fail:
  mov ax,4C01h
  int 21h
name db "KEYS.TXT",0
bufx:
