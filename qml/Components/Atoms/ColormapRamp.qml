// 色表按低值到高值排列；水平预览从左到右，竖向结果色标从下到上。
import QtQuick

Canvas {
    id: ramp

    property var colors: []
    property bool vertical: false

    implicitWidth: Theme.controlHeight
    implicitHeight: Theme.iconSizeSmall
    onColorsChanged: requestPaint()
    onVerticalChanged: requestPaint()
    onWidthChanged: requestPaint()
    onHeightChanged: requestPaint()
    onVisibleChanged: if (visible)
        requestPaint()

    onPaint: {
        const ctx = getContext("2d");
        ctx.clearRect(0, 0, width, height);
        if (!colors.length)
            return;
        if (colors.length === 1) {
            ctx.fillStyle = String(colors[0]);
        } else {
            const gradient = ctx.createLinearGradient(0, vertical ? height : 0, vertical ? 0 : width, 0);
            for (let index = 0; index < colors.length; ++index)
                gradient.addColorStop(index / (colors.length - 1), String(colors[index]));
            ctx.fillStyle = gradient;
        }
        ctx.fillRect(0, 0, width, height);
    }
}
