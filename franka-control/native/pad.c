#define SDL_MAIN_HANDLED
#include <SDL2/SDL.h>
#include "pad.h"

int mmic_init(void) {
    SDL_SetMainReady();
    SDL_SetHint(SDL_HINT_JOYSTICK_ALLOW_BACKGROUND_EVENTS, "1");
    if (SDL_InitSubSystem(SDL_INIT_GAMECONTROLLER) != 0) return -1;
    SDL_JoystickEventState(SDL_IGNORE);
    SDL_GameControllerEventState(SDL_IGNORE);
    return 0;
}

void mmic_shutdown(void) { SDL_QuitSubSystem(SDL_INIT_GAMECONTROLLER); }
const char *mmic_error(void) { return SDL_GetError(); }
int mmic_count(void) {
    SDL_PumpEvents();
    SDL_JoystickUpdate();
    return SDL_NumJoysticks();
}

int mmic_info(int index, Device *d) {
    SDL_Joystick *j = SDL_JoystickOpen(index);
    if (!j) return -1;
    d->index = index;
    d->instance = SDL_JoystickInstanceID(j);
    d->axes = SDL_JoystickNumAxes(j);
    d->buttons = SDL_JoystickNumButtons(j);
    d->hats = SDL_JoystickNumHats(j);
    d->mapped = SDL_IsGameController(index);
    SDL_JoystickGetGUIDString(SDL_JoystickGetGUID(j), d->guid, sizeof(d->guid));
    const char *name = SDL_JoystickName(j);
    SDL_strlcpy(d->name, name ? name : "(unnamed)", sizeof(d->name));
    SDL_JoystickClose(j);
    return 0;
}

// SDL can retain a logical mapping for a GUID that was previously attached
// with a different layout. Check its physical bindings against this instance.
static int bound(SDL_Joystick *j, SDL_GameControllerButtonBind b) {
    switch (b.bindType) {
    case SDL_CONTROLLER_BINDTYPE_AXIS:
        return b.value.axis >= 0 && b.value.axis < SDL_JoystickNumAxes(j);
    case SDL_CONTROLLER_BINDTYPE_BUTTON:
        return b.value.button >= 0 && b.value.button < SDL_JoystickNumButtons(j);
    case SDL_CONTROLLER_BINDTYPE_HAT:
        return b.value.hat.hat >= 0 && b.value.hat.hat < SDL_JoystickNumHats(j);
    default:
        return 0;
    }
}

void *mmic_open(int index, int instance) {
    SDL_GameController *c = SDL_GameControllerOpen(index);
    if (!c) return NULL;
    SDL_Joystick *j = SDL_GameControllerGetJoystick(c);
    if (SDL_JoystickInstanceID(j) != instance) {
        SDL_GameControllerClose(c);
        SDL_SetError("device changed during selection");
        return NULL;
    }
    for (int i = 0; i < 6; ++i) {
        if (!bound(j, SDL_GameControllerGetBindForAxis(c, (SDL_GameControllerAxis)i))) {
            SDL_GameControllerClose(c);
            SDL_SetError("missing mapped axis %d", i);
            return NULL;
        }
    }
    for (int i = 0; i < 4; ++i) {
        if (!bound(j, SDL_GameControllerGetBindForButton(c, (SDL_GameControllerButton)i))) {
            SDL_GameControllerClose(c);
            SDL_SetError("missing mapped ABXY button %d", i);
            return NULL;
        }
    }
    return c;
}

void mmic_close(void *handle) { SDL_GameControllerClose(handle); }

int mmic_read(void *handle, int16_t axes[6], uint8_t buttons[15]) {
    SDL_GameController *c = handle;
    SDL_PumpEvents();
    SDL_GameControllerUpdate();
    if (!SDL_GameControllerGetAttached(c)) return -1;
    // These are standardized *logical* controls. SDL resolves hats, axes
    // and physical button indices according to the device GUID mapping.
    for (int i = 0; i < 6; ++i)
        axes[i] = SDL_GameControllerGetAxis(c, (SDL_GameControllerAxis)i);
    for (int i = 0; i < 15; ++i)
        buttons[i] = SDL_GameControllerGetButton(c, (SDL_GameControllerButton)i);
    return SDL_GameControllerGetAttached(c) ? 0 : -1;
}
