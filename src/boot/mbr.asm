; Master boot record for a new hard disk: starts the active partition.
; Build: nasm -f bin -o mbr.bin mbr.asm
bits 16
org 0x600
        cli
        xor ax, ax
        mov ss, ax
        mov sp, 0x7C00
        sti
        mov ds, ax
        mov es, ax
        mov si, sp
        mov di, 0x600
        mov cx, 256
        cld
        rep movsw
        jmp 0:start
start:  mov si, 0x7BE
        mov cl, 4
next:   test byte [si], 0x80
        jnz found
        add si, 16
        loop next
        int 0x18                ; no active partition: no boot device
found:  mov eax, [si + 8]
        mov [lba], eax
        mov dl, 0x80
        push si
        mov si, packet
        mov ah, 0x42
        int 0x13
        pop si
        jc error
        cmp word [0x7DFE], 0xAA55
        jne error
        jmp 0:0x7C00
error:  int 0x18
packet: dw 16, 1, 0x7C00, 0
lba:    dd 0, 0
