// SPDX-License-Identifier: MPL-2.0
using UnityEngine;

public static class LegacyGuiHarness {
    public static int Run(Camera camera, GUILayer layer, GUITexture image, GUIText label, Font font, Texture2D tex) {
        camera.rect = new Rect(.25f,.25f,.5f,.5f);
        image.transform.position = new Vector3(.5f,.5f,0);
        image.transform.localScale = new Vector3(.5f,.5f,1);
        image.texture = tex;
        image.color = new Color(.25f,.5f,.5f,.5f);
        image.pixelInset = new Rect(3,5,8,12);
        image.border = new RectOffset(2,3,4,5);
        var b = image.border;
        if (b.left!=2 || b.right!=3 || b.top!=4 || b.bottom!=5) return 1;
        if (image.pixelInset.x!=3 || image.pixelInset.height!=12) return 2;
        var r = image.GetScreenRect(camera);
        if (r.x!=243 || r.y!=185 || r.width!=168 || r.height!=132) return 3;
        if (image.GetScreenRect(null).width!=328) return 4;
        var p = new Vector3(320,240,0);
        if (!image.HitTest(p,camera) || image.HitTest(new Vector3(411,200,0),camera)) return 5;
        if (!object.ReferenceEquals(layer.HitTest(p),image)) return 6;
        label.font=font;
        label.text="A\tB\nCD";
        label.fontSize=20;
        label.fontStyle=FontStyle.Bold;
        label.anchor=TextAnchor.MiddleCenter;
        label.alignment=TextAlignment.Center;
        label.richText=true;
        label.tabSize=3;
        label.lineSpacing=1.25f;
        label.pixelOffset=new Vector2(1,2);
        label.color=new Color(.25f,.5f,1,1);
        if (label.fontSize!=20 || label.fontStyle!=FontStyle.Bold || label.anchor!=TextAnchor.MiddleCenter || label.alignment!=TextAlignment.Center) return 7;
        if (!label.richText || label.tabSize!=3 || label.lineSpacing!=1.25f) return 8;
        if (label.pixelOffset.x!=1 || label.pixelOffset.y!=2 || label.color.g!=.5f) return 9;
        label.transform.position = new Vector3(.5f,.5f,1);
        var box=label.GetScreenRect(camera);
        if (box.width<=0 || box.height<=0 || !label.HitTest(p,camera)) return 10;
        label.tabSize=8;
        if (label.GetScreenRect(camera).width<=box.width) return 11;
        if (!object.ReferenceEquals(layer.HitTest(p),label)) return 12;
        label.enabled=false;
        if (!object.ReferenceEquals(layer.HitTest(p),image)) return 13;
        label.enabled=true;
        label.gameObject.layer=3;
        camera.cullingMask=1;
        if (!object.ReferenceEquals(layer.HitTest(p),image)) return 14;
        camera.cullingMask=-1;
        label.pixelOffset = new Vector2(155,2);
        return 0;
    }
}
