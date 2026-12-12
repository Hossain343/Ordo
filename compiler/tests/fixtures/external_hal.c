/* SDK-independent fixture exercising the real-device ABI at link time. */
#include <stdbool.h>
#include <stdint.h>
static bool pins[256];
static uint32_t word;
uint8_t ordo_pin_read(uint8_t pin) { return pins[pin]; }
void ordo_pin_write(uint8_t pin, bool state) { pins[pin] = state; }
uint32_t ordo_mem_read(uint64_t address) { (void)address; return word; }
void ordo_mem_write(uint64_t address, uint32_t value) { (void)address; word = value; }
void ordo_sleep(uint64_t microseconds) { (void)microseconds; }
extern int ordo_main(void);
int main(void) { return ordo_main(); }
