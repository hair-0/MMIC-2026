#define SDL_MAIN_HANDLED
#include <SDL2/SDL.h>
#include <assert.h>
#include <stdio.h>
#include "pad.h"

int main(void) {
    assert(mmic_init() == 0);
    for (int n = 11; n <= 16; n += n == 11 ? 4 : 1) {
        int index = SDL_JoystickAttachVirtual(SDL_JOYSTICK_TYPE_GAMECONTROLLER, 6, n, 1);
        assert(index >= 0);
        Device d = {0};
        assert(mmic_count() > 0 && mmic_info(index, &d) == 0 && d.mapped && d.buttons == n);
        assert(!mmic_open(index, d.instance + 1));
        void *controller = mmic_open(index, d.instance);
        assert(controller);
        SDL_Joystick *joystick = SDL_JoystickFromInstanceID(d.instance);
        assert(joystick);
        int16_t axes[6];
        uint8_t buttons[15];
        assert(SDL_JoystickSetVirtualButton(joystick, 0, 1) == 0);
        assert(SDL_JoystickSetVirtualAxis(joystick, 0, -16384) == 0);
        assert(SDL_JoystickSetVirtualAxis(joystick, 4, 32767) == 0);
        assert(mmic_read(controller, axes, buttons) == 0);
        assert(buttons[0] && axes[0] == -16384 && axes[4] == 32767);
        assert(SDL_JoystickDetachVirtual(index) == 0);
        assert(mmic_read(controller, axes, buttons) != 0);
        mmic_close(controller);
        printf("PASS SDL virtual pad, %d buttons, axis + trigger + A + removal\n", n);
    }
    // A face button can never be substituted for a missing trigger.
    int partial = SDL_JoystickAttachVirtual(SDL_JOYSTICK_TYPE_GAMECONTROLLER, 5, 10, 1);
    Device d = {0};
    assert(partial >= 0 && mmic_info(partial, &d) == 0);
    void *invalid = mmic_open(partial, d.instance);
    assert(!invalid);
    assert(SDL_JoystickDetachVirtual(partial) == 0);
    puts("PASS incomplete SDL trigger mapping rejected");
    mmic_shutdown();
}
