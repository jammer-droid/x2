using System.Collections.Generic;
using NUnit.Framework;
using X2.Visualizer;

public class PlayerCombatSoundsTests
{
    [Test]
    public void SlashPlaysOncePerStartedAttackButNotDuringCooldownOrDeath()
    {
        var played = new List<string>();
        var sounds = new PlayerCombatSounds(() => played.Add("slash"), () => played.Add("hit"));
        var prediction = new Prediction(TestMap.Create(), 7, _ => { });
        sounds.Attack(prediction); // 첫 상태를 받기 전
        prediction.Receive(new X2.Update { Tick = 10 }, new Player { Hp = 30 });
        prediction.Run(10, 0, 0, Direction.None);
        Assert.IsTrue(sounds.Attack(prediction));
        Assert.IsFalse(sounds.Attack(prediction));
        prediction.Run(13, 0, 0, Direction.None);
        Assert.IsTrue(sounds.Attack(prediction));
        prediction.Receive(new X2.Update { Tick = 14 }, new Player { Hp = 0 });
        prediction.Run(16, 0, 0, Direction.None);
        Assert.IsFalse(sounds.Attack(prediction));

        CollectionAssert.AreEqual(new[] { "slash", "slash" }, played);
    }

    [Test]
    public void OnlyANewerLossOfMyHpPlaysAHitIncludingTheLethalOne()
    {
        const uint me = 7, other = 8;
        var played = new List<string>();
        string when = "";
        var sounds = new PlayerCombatSounds(() => played.Add("slash " + when), () => played.Add("hit " + when));
        var map = TestMap.Create();
        var mine = new EntityView(map);
        var theirs = new EntityView(map);
        void Receive(uint id, ulong tick, uint hp, ulong attackUntil = 0)
        {
            when = $"{id}:{tick}";
            var state = new X2.EntityState { Update = new X2.Update { Id = id, Tick = tick } };
            var player = new Player { Hp = hp, AttackUntil = attackUntil };
            var entity = id == me ? mine : theirs;
            sounds.Hit(me, id, entity.Receive(state, player, 0));
        }

        Receive(me, 10, 20);
        Receive(me, 11, 20, 15); // 내 공격이 서버 상태에 돌아와도 베는 소리를 되풀이하지 않는다.
        Receive(other, 12, 30, 15);
        Receive(other, 13, 20);
        Receive(me, 14, 10);
        Receive(me, 14, 10);
        Receive(me, 12, 20);
        Receive(me, 15, 10);
        Receive(me, 34, 0);
        Receive(me, 94, 30);

        CollectionAssert.AreEqual(new[] { "hit 7:14", "hit 7:34" }, played);
    }
}
