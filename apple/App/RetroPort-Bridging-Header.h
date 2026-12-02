#include <stddef.h>
#include <stdbool.h>
#include <stdint.h>

void *retroport_player_create(void *layer, uint32_t width, uint32_t height, float scale, const char *directory);
void retroport_player_resize(void *player, uint32_t width, uint32_t height, float scale);
void retroport_player_pointer(void *player, uint8_t phase, float x, float y);
void retroport_player_back(void *player);
void retroport_player_save(const void *player);
const char *retroport_player_input_layout(const void *player);
bool retroport_player_command(void *player, const char *command);
int32_t retroport_player_tick(void *player, uint16_t pressed, uint16_t taps, double timestamp);
void retroport_player_destroy(void *player);
const void *retroport_player_audio(const void *player);
void retroport_audio_fill(const void *audio, float *left, float *right, size_t count);
void retroport_audio_release(const void *audio);
