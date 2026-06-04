org 0x0000

; Print message
mov ax, 0x0900
mov dx, msg
int 0x21

; Halt a program
mov ax, 0x4C00
int 0x21

msg db "Hello, World!", 0x0D, 0x0A, "$"