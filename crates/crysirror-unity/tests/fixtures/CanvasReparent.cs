// SPDX-License-Identifier: MPL-2.0
using System.Collections.Generic;
using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.UI;

public static class CanvasReparent {
    static int clicks;
    static EventSystem system;
    static Button slot;
    static GameObject dialog;

    public static void Setup(GameObject root, GameObject child, GameObject panel) {
        system = root.AddComponent<EventSystem>();
        root.AddComponent<GraphicRaycaster>();
        dialog = panel;
        dialog.SetActive(false);
        slot = child.AddComponent<Button>();
        slot.targetGraphic = child.GetComponent<Image>();
        slot.onClick.AddListener(Confirm);
    }

    static void Confirm() {
        clicks++;
        dialog.SetActive(true);
    }

    public static int Click(int x, int y) {
        var pointer = new PointerEventData(system);
        pointer.position = new Vector2(x, y);
        pointer.button = PointerEventData.InputButton.Left;
        var hits = new List<RaycastResult>();
        system.RaycastAll(pointer, hits);
        if (hits.Count == 0) return 0;
        var target = hits[0].gameObject;
        if (target != slot.gameObject) return -1;
        var pressed = ExecuteEvents.ExecuteHierarchy(target, pointer, ExecuteEvents.pointerDownHandler);
        ExecuteEvents.Execute(pressed, pointer, ExecuteEvents.pointerUpHandler);
        if (pressed == ExecuteEvents.GetEventHandler<IPointerClickHandler>(target))
            ExecuteEvents.Execute(pressed, pointer, ExecuteEvents.pointerClickHandler);
        return dialog.activeSelf ? clicks : -2;
    }
}
