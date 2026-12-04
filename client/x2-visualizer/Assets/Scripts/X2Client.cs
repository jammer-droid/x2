using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using Google.Protobuf;
using UnityEngine;
using X2;

/// gw에 붙어 entity 하나를 spawn하고, 받은 EntityState로 entity마다 구를 그린다. 서버 좌표 (x, y)는 바닥 평면 (x, 0, z)에 놓고, 위치를 담은 구역 번호로 색을 칠한다.
/// 내가 spawn한 entity는 크게 그린다.
public class X2Client : MonoBehaviour
{
    [SerializeField] string gwAddress = "127.0.0.1:9003";
    [SerializeField] float sphereSize = 20f;
    [SerializeField] Vector2 spawnPosition = new(250, 500);

    [DllImport("x2")] static extern IntPtr x2_connect(string addr);
    [DllImport("x2")] static extern int x2_poll(IntPtr c, byte[] buf, UIntPtr cap);
    [DllImport("x2")] static extern int x2_send(IntPtr c, uint channel, byte[] buf, UIntPtr len);
    [DllImport("x2")] static extern void x2_close(IntPtr c);

    // src/ffi.rs의 반환 상태. 이름과 값을 그대로 옮긴다.
    const int X2_OK = 0;
    const int X2_EMPTY = 0;
    const int X2_DISCONNECTED = -1;
    const int X2_BUF_TOO_SMALL = -2;
    const int X2_NOT_CONNECTED = -3;
    const int X2_TOO_LARGE = -4;
    const int X2_BAD_CHANNEL = -5;

    // net의 Channel 선언 순서
    const uint Ordered = 0;
    const float MineScale = 2f;

    // net의 MAX_LARGE_LEN. 어느 채널로 온 메시지든 담긴다.
    readonly byte[] buf = new byte[1024 * 1024];
    readonly Dictionary<uint, Renderer> spheres = new();
    static readonly Color[] zoneColors = { Color.red, Color.blue };
    IntPtr client;
    bool spawnSent;
    uint? mine; // Spawned로 받은 내 entity id

    void Start()
    {
        client = x2_connect(gwAddress);
        if (client == IntPtr.Zero)
            Debug.LogError($"x2_connect failed: {gwAddress}");
    }

    void Update()
    {
        if (client == IntPtr.Zero)
            return;
        int n;
        while ((n = x2_poll(client, buf, (UIntPtr)buf.Length)) > X2_EMPTY)
        {
            var packet = Packet.Parser.ParseFrom(buf, 0, n);
            switch (packet.BodyCase)
            {
                case Packet.BodyOneofCase.EntityState:
                    Draw(packet.EntityState);
                    break;
                case Packet.BodyOneofCase.Spawned:
                    mine = packet.Spawned.Id;
                    if (spheres.TryGetValue(packet.Spawned.Id, out var s))
                        s.transform.localScale = Vector3.one * sphereSize * MineScale;
                    break;
                case Packet.BodyOneofCase.Despawn:
                    if (spheres.Remove(packet.Despawn.Id, out var gone))
                        Destroy(gone.gameObject);
                    break;
            }
        }
        if (n == X2_DISCONNECTED)
        {
            Debug.LogWarning($"x2_poll: {n}, disconnected from {gwAddress}");
            x2_close(client);
            client = IntPtr.Zero;
            return;
        }
        // 연결되기 전(x2_poll이 Connected를 꺼내기 전)에는 X2_NOT_CONNECTED가 오므로 보낼 때까지 frame마다 다시 시도한다.
        if (!spawnSent)
        {
            var spawn = new Packet { Spawn = new Spawn { X = spawnPosition.x, Y = spawnPosition.y } }.ToByteArray();
            spawnSent = x2_send(client, Ordered, spawn, (UIntPtr)spawn.Length) == X2_OK;
        }
    }

    void Draw(EntityState state)
    {
        var u = state.Update;
        if (!spheres.TryGetValue(u.Id, out var sphere))
        {
            sphere = GameObject.CreatePrimitive(PrimitiveType.Sphere).GetComponent<Renderer>();
            sphere.name = $"entity {u.Id}";
            sphere.transform.localScale = Vector3.one * sphereSize * (u.Id == mine ? MineScale : 1f);
            spheres.Add(u.Id, sphere);
        }
        sphere.transform.position = new Vector3(u.X, 0, u.Y);
        sphere.material.color = zoneColors[state.Zone % zoneColors.Length];
    }

    void OnDestroy()
    {
        if (client != IntPtr.Zero)
            x2_close(client);
    }
}
