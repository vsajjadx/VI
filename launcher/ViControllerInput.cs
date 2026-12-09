using System;
using System.Runtime.InteropServices;

internal sealed class ViControllerInput
{
    private const byte TriggerThreshold = 30;
    private const short LeftDeadZone = 7849;
    private const short RightDeadZone = 8689;

    [StructLayout(LayoutKind.Sequential)]
    private struct State
    {
        internal uint Packet;
        internal ushort Buttons;
        internal byte LeftTrigger, RightTrigger;
        internal short LeftX, LeftY, RightX, RightY;
    }

    [DllImport("xinput1_4.dll", EntryPoint = "XInputGetState")]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    private static extern uint GetState(uint index, out State state);

    private bool available = true;
    private uint index;

    // Called by the settings tab timer. The selected device gets one read per
    // tick. Only a disconnect causes a scan for another device.
    internal bool TryRead(out uint pressed)
    {
        pressed = 0;
        if (!available) return false;
        try
        {
            State state;
            if (GetState(index, out state) != 0)
            {
                uint next;
                for (next = 0; next < 4; next++)
                {
                    if (next != index && GetState(next, out state) == 0) break;
                }
                if (next == 4) return false;
                index = next;
            }

            pressed = state.Buttons;
            if (state.LeftTrigger > TriggerThreshold) pressed |= Mask("LT");
            if (state.RightTrigger > TriggerThreshold) pressed |= Mask("RT");
            pressed |= Directions(state.LeftX, state.LeftY, LeftDeadZone) << 18;
            pressed |= Directions(state.RightX, state.RightY, RightDeadZone) << 22;
            return true;
        }
        catch (DllNotFoundException) { available = false; }
        catch (EntryPointNotFoundException) { available = false; }
        return false;
    }

    internal static bool IsPressed(uint pressed, string action)
    {
        return (pressed & Mask(action)) != 0;
    }

    private static uint Directions(short x, short y, short deadZone)
    {
        uint flags = 0;
        if (y > deadZone) flags |= 1;
        if (y < -deadZone) flags |= 2;
        if (x < -deadZone) flags |= 4;
        if (x > deadZone) flags |= 8;
        return flags;
    }

    private static uint Mask(string action)
    {
        switch (action)
        {
            case "Up": return 0x0001;
            case "Down": return 0x0002;
            case "Left": return 0x0004;
            case "Right": return 0x0008;
            case "Menu": return 0x0010;
            case "View": return 0x0020;
            case "L3": return 0x0040;
            case "R3": return 0x0080;
            case "LB": return 0x0100;
            case "RB": return 0x0200;
            case "A": return 0x1000;
            case "B": return 0x2000;
            case "X": return 0x4000;
            case "Y": return 0x8000;
            case "LT": return 1u << 16;
            case "RT": return 1u << 17;
            case "LeftUp": return 1u << 18;
            case "LeftDown": return 1u << 19;
            case "LeftLeft": return 1u << 20;
            case "LeftRight": return 1u << 21;
            case "RightUp": return 1u << 22;
            case "RightDown": return 1u << 23;
            case "RightLeft": return 1u << 24;
            case "RightRight": return 1u << 25;
            default: return 0;
        }
    }
}
