using UnityEngine;
using UnityEngine.UI;
using X2.Visualizer;

/// 모든 entity가 공유하는 그림. 종류에 따라 걷는 시트와 전투 그림을 고른다.
public sealed class EntityPictures
{
    internal enum Kind { Player, Npc, Monster, Item, Patrol }
    readonly Sprite[][] ninjas, characters, monsters;
    readonly Sprite[] slashes, item;
    readonly Font nameFont;
    readonly Sprite bar;

    public EntityPictures(Sprite[][] ninjas, Sprite[][] characters, Sprite[][] monsters, Sprite item, Sprite[] slashes, Sprite bar, Font nameFont)
    {
        this.nameFont = nameFont;
        this.ninjas = ninjas;
        this.characters = characters;
        this.monsters = monsters;
        this.item = new[] { item };
        this.slashes = slashes;
        this.bar = bar;
    }

    Sprite[] NinjaSheet(uint sprite) => ninjas[sprite % ninjas.Length];
    public Sprite Preview(uint sprite) => NinjaSheet(sprite)[0];

    public Picture Create(uint id, Player player, MapView view, Transform map) => player.KindCase switch
    {
        Player.KindOneofCase.Item => new Picture(id, player, Kind.Item, view, map, item, null, bar, nameFont),
        Player.KindOneofCase.Monster => new Picture(id, player, Kind.Monster, view, map, monsters[player.Sprite], null, bar, nameFont),
        Player.KindOneofCase.Npc when player.Npc.Patrol != null => new Picture(id, player, Kind.Patrol, view, map, characters[id % characters.Length], null, bar, nameFont),
        Player.KindOneofCase.Npc => new Picture(id, player, Kind.Npc, view, map, characters[id % characters.Length], slashes, bar, nameFont),
        _ => new Picture(id, player, Kind.Player, view, map, NinjaSheet(player.Sprite), slashes, bar, nameFont),
    };

    /// 월드의 본체와 그 자식들, 전체 맵 위의 점은 함께 생기고 사라진다.
    public sealed class Picture
    {
        const float BarHeight = 0.15f;
        public string Nickname { get; }
        public uint SpriteNumber { get; }
        readonly MonsterSpec monster;
        readonly LineRenderer ring;
        public EntityView Received { get; }
        internal Kind Kind { get; }
        readonly MapView view;
        readonly Sprite[] walk, slashes;
        readonly SpriteRenderer body, slash, hpBack, hpFill;
        readonly MeshRenderer nameRenderer;
        readonly Image marker;

        internal Picture(uint id, Player player, Kind kind, MapView view, Transform map, Sprite[] walk, Sprite[] slashes, Sprite bar, Font nameFont)
        {
            Received = new EntityView(view);
            Kind = kind;
            Nickname = player.Nickname;
            SpriteNumber = player.Sprite;
            monster = player.Monster is Monster m ? view.Monsters[(int)m.Species] : null;
            this.view = view;
            this.walk = walk;
            this.slashes = slashes;
            body = new GameObject($"entity {id}").AddComponent<SpriteRenderer>();
            body.sortingOrder = 2;
            if (monster != null && monster.Attack != MonsterAttack.Melee)
            {
                bool area = monster.Attack == MonsterAttack.Area;
                ring = new GameObject(area ? "area" : "impact").AddComponent<LineRenderer>();
                ring.transform.SetParent(body.transform, false);
                ring.sharedMaterial = body.sharedMaterial;
                ring.sortingOrder = area ? 1 : 3;
                ring.useWorldSpace = false;
                ring.loop = true;
                ring.widthMultiplier = 0.1f;
                ring.startColor = ring.endColor = area ? new Color(1f, 0.45f, 0f) : Color.cyan;
                ring.positionCount = area ? 48 : 4;
                for (int i = 0; i < ring.positionCount; i++)
                {
                    var angle = i * (2 * Mathf.PI / ring.positionCount);
                    ring.SetPosition(i, new Vector3(Mathf.Cos(angle), Mathf.Sin(angle)) * (area ? monster.Radius : 1));
                }
                ring.enabled = false;
            }
            if (kind == Kind.Player || kind == Kind.Npc || kind == Kind.Patrol)
            {
                var label = new GameObject("name").AddComponent<TextMesh>();
                label.transform.SetParent(body.transform, false);
                label.transform.localPosition = new Vector3(0, 0.8f, -0.1f);
                label.anchor = TextAnchor.LowerCenter;
                label.font = nameFont;
                label.fontSize = 32;
                label.characterSize = 0.1f;
                label.richText = false;
                label.text = Nickname;
                nameRenderer = label.GetComponent<MeshRenderer>();
                nameRenderer.sharedMaterial = label.font.material;
                nameRenderer.sortingOrder = 4;
            }
            if (slashes != null)
                slash = Child("slash");
            if (kind != Kind.Item)
            {
                hpBack = Bar(bar, -0.1f, new Color(0, 0, 0, 0.6f));
                hpFill = Bar(bar, -0.2f, Color.red);
            }
            marker = new GameObject($"marker {id}").AddComponent<Image>();
            marker.transform.SetParent(map, false);
            marker.rectTransform.sizeDelta = new Vector2(8, 8);
            marker.raycastTarget = false;
        }

        SpriteRenderer Child(string name)
        {
            var layer = new GameObject(name).AddComponent<SpriteRenderer>();
            layer.transform.SetParent(body.transform, false);
            layer.sortingOrder = 2;
            layer.enabled = false;
            return layer;
        }

        SpriteRenderer Bar(Sprite sprite, float z, Color color)
        {
            var layer = Child("hp");
            layer.sortingOrder = 4;
            layer.transform.localPosition = new Vector3(-0.5f, walk[0].bounds.max.y + BarHeight, z);
            layer.transform.localScale = new Vector3(1, BarHeight, 1);
            layer.sprite = sprite;
            layer.color = color;
            return layer;
        }

        public void Draw(Vector2 position, Facing facing, float attacked, float now, bool mapOpen, bool mine)
        {
            var hp = Received.Hp;
            var bodyPosition = position;
            var distance = monster?.Attack == MonsterAttack.Melee && hp > 0 ? Received.LungeDistance(attacked) : 0f;
            body.color = distance < 0 ? new Color(1f, 0.55f, 0.3f) : Color.white;
            if (distance != 0)
            {
                var (dx, dy) = MapView.Toward(facing.Look);
                bodyPosition += new Vector2(dx, dy) * distance;
            }
            body.transform.position = bodyPosition;
            if (ring != null)
            {
                if (monster.Attack == MonsterAttack.Area)
                    ring.enabled = hp > 0 && attacked < 0;
                else
                {
                    var impact = Received.Impact;
                    ring.enabled = impact != null && attacked >= 0 && attacked < view.AttackTicks;
                    if (ring.enabled)
                    {
                        ring.transform.position = new Vector3(impact.X, impact.Y);
                        ring.transform.localScale = Vector3.one * (0.2f + 0.6f * attacked / view.AttackTicks);
                    }
                }
            }
            body.sprite = walk[Kind == Kind.Item ? 0 : facing.WalkFrame(now)];
            body.enabled = Kind == Kind.Item || Received.BodyVisible(now);
            if (slash != null)
            {
                var frame = (int)(attacked / view.AttackTicks * slashes.Length);
                slash.enabled = hp > 0 && attacked >= 0 && frame < slashes.Length;
                if (slash.enabled)
                {
                    slash.sprite = slashes[frame];
                    var (dx, dy) = MapView.Toward(facing.Look);
                    slash.transform.localPosition = new Vector3(dx, dy, -0.1f);
                    slash.transform.localRotation = Quaternion.Euler(0, 0, Mathf.Atan2(dy, dx) * Mathf.Rad2Deg);
                }
            }
            if (hpFill != null)
            {
                hpBack.enabled = hpFill.enabled = hp > 0;
                hpFill.transform.localScale = new Vector3((float)hp / (monster?.MaxHp ?? view.MaxHp), BarHeight, 1);
            }
            if (nameRenderer != null)
                nameRenderer.enabled = hp > 0;
            marker.enabled = Kind == Kind.Item || hp > 0;
            if (mapOpen)
            {
                marker.rectTransform.anchorMin = marker.rectTransform.anchorMax = new Vector2(position.x / view.Width, position.y / view.Height);
                marker.color = mine ? Color.red : Color.white;
            }
        }

        public void Despawn()
        {
            if (Application.isPlaying)
            {
                Object.Destroy(body.gameObject);
                Object.Destroy(marker.gameObject);
            }
            else
            {
                Object.DestroyImmediate(body.gameObject);
                Object.DestroyImmediate(marker.gameObject);
            }
        }
    }
}
