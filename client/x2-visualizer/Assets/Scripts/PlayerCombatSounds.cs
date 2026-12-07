using System;

public sealed class PlayerCombatSounds
{
    readonly Action slash, hit;

    public PlayerCombatSounds(Action slash, Action hit)
    {
        this.slash = slash;
        this.hit = hit;
    }

    public bool Attack(Prediction prediction)
    {
        if (!prediction.Attack())
            return false;
        slash();
        return true;
    }

    public void Hit(uint? mine, uint id, bool damaged)
    {
        if (damaged && id == mine)
            hit();
    }
}
