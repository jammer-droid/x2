using System.Collections.Generic;
using NUnit.Framework;

public class NpcNicknameTests
{
    [Test]
    public void SpawnedNpcsRemainDistinctAcrossClientsAndFromMapResidents()
    {
        var names = new HashSet<string>();
        for (int i = 1; i <= 900; i++) names.Add($"주민{i}");
        foreach (uint owner in new[] { 1u, 2u, uint.MaxValue })
            foreach (uint serial in new[] { 0u, 1u, uint.MaxValue })
            {
                string name = X2Client.NpcNickname(owner, serial);
                Assert.IsTrue(names.Add(name));
                Assert.That(name.Length, Is.InRange(1, 12));
            }
    }
}
