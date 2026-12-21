@ LLM Boy Advance - nested call out of an IRQ handler (ARM, IWRAM).
@ lba_nest_call(fn): saves SPSR_irq / LR_irq on the IRQ stack (8 bytes), switches to System
@ mode with IRQs enabled and calls fn on the user stack, then switches back. Used for the
@ sound work at the end of the VBlank IRQ (core/irq.iwram.c): the SIO and TM3 IRQs can
@ interrupt it, so mixing in the IRQ never delays the link. The IRQ stack is only 0xA0
@ bytes (gba_cart.ld), which is why the heavy work runs on the user stack.
    .section .iwram, "ax", %progbits
    .arm
    .align 2
    .global lba_nest_call
    .type lba_nest_call, %function
lba_nest_call:
    mrs     r1, spsr
    stmfd   sp!, {r1, lr}           @ IRQ stack: SPSR_irq, LR_irq (a nested IRQ overwrites both)
    mrs     r1, cpsr
    bic     r1, r1, #0xDF           @ mode bits + I
    orr     r1, r1, #0x1F           @ System mode, IRQs on
    msr     cpsr_c, r1
    stmfd   sp!, {lr}               @ LR_usr of the interrupted code (banked with System)
    mov     lr, pc
    bx      r0
    ldmfd   sp!, {lr}
    mrs     r1, cpsr
    bic     r1, r1, #0xDF
    orr     r1, r1, #0x92           @ IRQ mode, IRQs off
    msr     cpsr_c, r1
    ldmfd   sp!, {r1, lr}
    msr     spsr_cf, r1
    bx      lr
    .size lba_nest_call, .-lba_nest_call
