#import <GameController/GameController.h>
#include <stdint.h>

uint16_t retroport_gamepad_pressed(void)
{
    @autoreleasepool {
        GCExtendedGamepad *pad = GCController.current.extendedGamepad;
        if (pad == nil) {
            for (GCController *controller in GCController.controllers) {
                pad = controller.extendedGamepad;
                if (pad != nil) break;
            }
        }
        if (pad == nil) return 0;

        // Physical locations in the Standard Gamepad layout used by retroport-controls.
        const float x = pad.leftThumbstick.xAxis.value;
        const float y = pad.leftThumbstick.yAxis.value;
        uint16_t mask = 0;
        if (pad.buttonA.isPressed) mask |= 1 << 0;
        if (pad.buttonB.isPressed) mask |= 1 << 1;
        if (pad.buttonX.isPressed) mask |= 1 << 2;
        if (pad.buttonY.isPressed) mask |= 1 << 3;
        if (pad.leftShoulder.isPressed) mask |= 1 << 4;
        if (pad.rightShoulder.isPressed) mask |= 1 << 5;
        if (pad.buttonOptions.isPressed) mask |= 1 << 8;
        if (pad.buttonMenu.isPressed) mask |= 1 << 9;
        if (pad.dpad.up.isPressed || y > 0.4f) mask |= 1 << 12;
        if (pad.dpad.down.isPressed || y < -0.4f) mask |= 1 << 13;
        if (pad.dpad.left.isPressed || x < -0.4f) mask |= 1 << 14;
        if (pad.dpad.right.isPressed || x > 0.4f) mask |= 1 << 15;
        return mask;
    }
}
