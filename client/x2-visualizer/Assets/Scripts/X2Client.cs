using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using UnityEngine;
using X2;

/// gw에 붙어 받은 EntityState로 entity마다 구를 그린다. 서버 좌표 (x, y)는 바닥 평면 (x, 0, z)에 놓고, 권한 node 번호로 색을 칠한다.
public class X2Client : MonoBehaviour
{
    [SerializeField] string gwAddress = "127.0.0.1:9003";
    [SerializeField] float sphereSize = 20f;

    [DllImport("x2")] static extern IntPtr x2_connect(string addr);
    [DllImport("x2")] static extern int x2_poll(IntPtr c, byte[] buf, UIntPtr cap);
    [DllImport("x2")] static extern void x2_close(IntPtr c);

    // net의 MAX_LARGE_LEN. 어느 채널로 온 메시지든 담긴다.
    readonly byte[] buf = new byte[1024 * 1024];
    readonly Dictionary<uint, Renderer> spheres = new();
    static readonly Color[] nodeColors = { Color.red, Color.blue };
    IntPtr client;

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
        while ((n = x2_poll(client, buf, (UIntPtr)buf.Length)) > 0)
        {
            var packet = Packet.Parser.ParseFrom(buf, 0, n);
            if (packet.BodyCase != Packet.BodyOneofCase.EntityState)
                continue;
            var state = packet.EntityState;
            var u = state.Update;
            if (!spheres.TryGetValue(u.Id, out var sphere))
            {
                sphere = GameObject.CreatePrimitive(PrimitiveType.Sphere).GetComponent<Renderer>();
                sphere.name = $"entity {u.Id}";
                sphere.transform.localScale = Vector3.one * sphereSize;
                spheres.Add(u.Id, sphere);
            }
            sphere.transform.position = new Vector3(u.X, 0, u.Y);
            sphere.material.color = nodeColors[state.Node % nodeColors.Length];
        }
        if (n < 0)
        {
            Debug.LogWarning($"x2_poll: {n}, disconnected from {gwAddress}");
            x2_close(client);
            client = IntPtr.Zero;
        }
    }

    void OnDestroy()
    {
        if (client != IntPtr.Zero)
            x2_close(client);
    }
}
