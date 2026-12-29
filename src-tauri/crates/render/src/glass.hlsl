// 歌詞的兩種畫法：折射玻璃與一般。形狀相同，顏色一律是預乘透明度。

cbuffer Line : register(b0) {
    float4 rect;     // 這一句在視窗裡的位置與大小（像素）
    float2 view;     // 視窗大小
    float2 ground;   // 背景貼圖的大小
    float4 valid;    // 背景貼圖裡有內容的範圍（像素）
    float4 tint;     // 歌詞顏色、不透明度
    float em;        // 字級
    float progress;  // 唱到第幾個字
    float margin;    // 背景比視窗多擷取的邊
    float reach;     // 距離記錄到字級的幾倍
    float2 grid;     // 形狀貼圖的大小
    float dim;       // 一般樣式：還沒唱的字要暗多少
    float stroke;    // 一般樣式：描邊的寬度，以字級為單位
    float4 clip;     // 只畫這個範圍（左上右下）
    float4 fade;     // 四邊各淡出多寬
    float4 panel;    // 底色與深淺
    float shadow;    // 一般樣式：陰影的濃度
    float2 wave;     // 水波：流到哪裡、起伏幾個字
    float upright;   // 直式，前緣是橫的
    float4 snow;     // 積雪：多厚，以字級為單位
};
Texture2D Field : register(t0);
Texture2D<float> Order : register(t1);
Texture2D Ground : register(t2);
SamplerState Smooth : register(s0);

struct Point { float4 at : SV_Position; float2 uv : TEXCOORD0; };

Point vertex(uint id : SV_VertexID) {
    Point p;
    p.uv = float2(id & 1, id >> 1);
    float2 at = (rect.xy + p.uv * rect.zw) / view;
    p.at = float4(at.x * 2 - 1, 1 - at.y * 2, 0, 1);
    return p;
}

float3 behind(float2 at, float level) {
    float3 seen = Ground.SampleLevel(Smooth, clamp(at, valid.xy + 0.5, valid.zw - 0.5) / ground, level).rgb;
    return lerp(seen, panel.rgb, panel.a);
}
float bright(float3 c) { return dot(c, float3(0.299, 0.587, 0.114)); }

// 超出範圍的不畫，邊緣淡出
float inside(float2 at) {
    float4 room = float4(at - clip.xy, clip.zw - at);
    float4 shown = saturate(room / max(fade, 0.001));
    return min(min(shown.x, shown.y), min(shown.z, shown.w));
}
float order(float2 uv) { return Order.Load(int3(uv * grid, 0)); }

// 唱到哪裡：前緣像水面一樣起伏，沿著前緣流動
float reached(Point p) {
    float2 local = p.uv * rect.zw / em;
    float along = lerp(local.y, local.x, upright);
    float rise = sin(along * 5.2 + wave.x) * 0.62 + sin(along * 9.4 - wave.x * 1.5) * 0.38;
    return progress + rise * wave.y - order(p.uv);
}

// 積在筆畫上緣的雪。只積在上面沒有其他筆畫擋住的地方，字才看得清楚
float4 snowed(Point p, float4 under) {
    if (snow.x <= 0) return under;
    float2 step = float2(0, em) / rect.zw;
    float along = p.uv.x * rect.z / em;
    float deep = snow.x * (0.72 + 0.28 * sin(along * 11) * sin(along * 4.3 + 1));
    float own = Field.Sample(Smooth, p.uv).r;
    float below = 0;
    for (int i = 1; i <= 4; i++)
        below = max(below, Field.Sample(Smooth, p.uv + step * deep * i / 4).r);
    // 往下蓋住一點筆畫，才像積在上面，不是浮著
    float rim = own * (1 - Field.Sample(Smooth, p.uv - step * deep * 0.5).r);
    float open = smoothstep(0.56, 0.7, Field.Sample(Smooth, p.uv - step * 0.16).a);
    float cover = saturate(max(below * (1 - own), rim)) * open;
    float3 color = lerp(float3(0.97, 0.985, 1), float3(0.76, 0.84, 0.94), saturate(rim * 0.8));
    return under * (1 - cover) + float4(color, 1) * cover * tint.a * inside(p.at.xy);
}

float4 plain(Point p) : SV_Target {
    float4 field = Field.Sample(Smooth, p.uv);
    float away = (field.a * 2 - 1) * reach; // 以字級為單位
    float edge = saturate((stroke - away) * em + 0.5) * 0.78;
    float soft = saturate(1 - away / reach);
    float back = 1 - (1 - edge) * (1 - soft * soft * shadow);

    float ahead = reached(p);
    float sung = saturate(ahead / 0.22);
    float3 waiting = lerp(tint.rgb, tint.rgb * 0.5 + float3(106, 106, 106) / 510, dim);
    float3 color = lerp(waiting, tint.rgb, sung);
    // 水面後方帶一道亮光，跟著波浪走
    float crest = saturate(1 - abs(ahead - 0.24) / 0.22) * saturate(wave.y * 5);
    color = lerp(color, 1, crest * 0.6);
    float cover = field.r;
    float4 result = float4(color * cover + panel.rgb * back * (1 - cover), cover + back * (1 - cover));
    return snowed(p, result * tint.a * inside(p.at.xy));
}

// 整塊的玻璃面板：後面的畫面轉成灰階並模糊，邊緣像鏡片一樣把裡面的畫面往外拉。
// 這裡的 em 是圓角，reach 是斜邊的寬度，單位都是像素
float4 slab(Point p) : SV_Target {
    float2 middle = rect.zw / 2;
    float2 q = p.uv * rect.zw - middle;
    float2 d = abs(q) - middle + em;
    float away = length(max(d, 0)) + min(max(d.x, d.y), 0) - em;
    float2 out_ = max(d, 0);
    float2 facing = (length(out_) > 0.001 ? normalize(out_) : (d.x > d.y ? float2(1, 0) : float2(0, 1))) * (q < 0 ? -1 : 1);
    float bevel = saturate(1 + away / reach);

    float2 at = p.at.xy + margin - facing * bevel * bevel * reach * 1.8;
    // 中間霧、邊緣清楚
    float level = lerp(4, 1, bevel), spread = lerp(14, 1, bevel);
    float seen = 0;
    for (int i = 0; i < 8; i++) {
        float2 around = at + float2(cos(i * 0.785), sin(i * 0.785)) * spread;
        seen += bright(Ground.SampleLevel(Smooth, clamp(around, valid.xy + 0.5, valid.zw - 0.5) / ground, level).rgb);
    }
    float3 color = lerp(seen / 8, panel.rgb, panel.a * (1 - 0.3 * bevel * bevel));

    // 左上來光，右下有較弱的反射
    float lit = dot(facing, normalize(float2(-0.55, -0.83)));
    float rim = smoothstep(-0.14 * reach, -0.03 * reach, away);
    color += rim * (0.07 + pow(saturate(lit), 2) * 0.26 + pow(saturate(-lit), 2) * 0.14);
    color += pow(bevel, 3) * 0.04 + (1 - p.uv.y) * 0.02;
    return float4(saturate(color), 1) * saturate(0.5 - away) * tint.a;
}

float4 pixel(Point p) : SV_Target {
    float4 field = Field.Sample(Smooth, p.uv);
    float cover = field.r;
    float2 slope = field.gb * 2 - 1;
    float steep = saturate(length(slope));
    float2 at = p.at.xy + margin;
    // 附近的平均亮度，決定要加亮還是壓暗才看得清楚
    float light = bright(behind(at, 5));

    float lifted = smoothstep(0.45, 0.75, light);
    float sung = saturate(reached(p) / 0.22);

    // 陰影往下偏一點，字才像浮著。亮底上還沒唱的字本身就深，陰影重了邊緣反而糊掉
    float away = Field.Sample(Smooth, p.uv - float2(0, em * 0.035) / rect.zw).a * 2 - 1;
    float shade = saturate(1 - max(away, 0));
    shade = shade * shade * shade * lerp(lerp(0.45, 0.30, lifted), lerp(0.45, 0.80, light), sung);
    if (cover + shade < 0.004) return snowed(p, 0);

    // 三種色光折射的程度不同，邊緣才有色散
    float2 bend = -slope * em * 0.42;
    float3 seen;
    seen.r = behind(at + bend * 0.88, 0.6).r;
    seen.g = behind(at + bend, 0.6).g;
    seen.b = behind(at + bend * 1.12, 0.6).b;
    // 霧面：混入附近的平均色，後面有字或線條時才不會跟筆畫攪在一起
    float3 calm = lerp(seen, behind(at + bend, 3.5), 0.45);
    float3 glass = lerp(lerp(calm, 1, lerp(0.54, 0.40, saturate(light * 4))), calm * 0.34, lifted);

    // 液體：唱過的部分填滿歌詞顏色，仍透出一點後面的顏色；前緣較亮
    float3 liquid = lerp(tint.rgb, seen, 0.07);
    float front = sung * (1 - sung) * 4;
    float3 color = lerp(glass, liquid, sung) + front * 0.25;

    // 左上來光：亮邊在左上，右下有較弱的反射。暗部只留一點，太重會變成金屬
    float2 facing = slope / max(steep, 0.001);
    float lit = dot(facing, normalize(float2(-0.55, -0.83)));
    float rim = smoothstep(0.30, 0.80, steep);
    color *= 1 - rim * saturate(0.35 - lit * 0.65) * lerp(0.30, 0.20, sung);
    color += rim * (pow(saturate(lit), 2) * 0.60 + pow(saturate(-lit), 4) * 0.30);

    float alpha = cover + shade * (1 - cover);
    float3 result = saturate(color) * cover + float3(0.02, 0.03, 0.05) * shade * (1 - cover);
    return snowed(p, float4(result, alpha) * tint.a * inside(p.at.xy));
}
