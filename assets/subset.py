"""Subset the embedded fonts to exactly what the UI draws.

Keeps the binary small: Inter (OFL) for thin numerals, Noto Sans SC (OFL)
for Chinese. Run once when the UI's strings change:

    python assets/subset.py
"""
import sys
from pathlib import Path
from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

HERE = Path(__file__).resolve().parent
import os
NOTO = Path(os.environ.get("NOTO_SANS_SC", r"C:\Windows\Fonts\NotoSansSC-VF.ttf"))

# Every string the UI can show. Keep in sync with the Rust sources; a
# missing glyph shows as tofu, so err on the side of including more.
CJK_TEXT = """
热水器遥控万和电远程控制已连接断开中加热保温待机当前水温设定目标固定普通瀑布洗速热健康浴省谷节能预约确认取消时间设备退出登录手机号密码请输入格式不正确先关闭该才能改已全部开机成功网络不可用服务器拒绝需要图形验证码暂不支持协议异常凭据存储响应正在账号或错误下线重连未知模式智慧洗周一二三四五六日年月秒剩余新鲜度优良好差峰有没绑设置关于版本刷新保存失败重试稍后再试连接超时请检查权限正在尝试恢复服务暂无法完成操作过程发生继续等待手动取消确定返回首页明天今晚早上中午下午次日每日每周末工作
"""
SYMBOLS = "°℃↑↓✓·—–-–―…×÷±•（），："
LATIN = "0123456789.:%,/ "
ASCII = "".join(chr(c) for c in range(0x20, 0x7F))


def subset_font(src: Path, dst: Path, text: str, **kw):
    opts = subset.Options()
    opts.layout_features = ["*"]
    opts.name_IDs = ["*"]
    opts.notdef_outline = True
    opts.recalc_bounds = True
    opts.drop_tables += ["DSIG"]
    font = subset.load_font(str(src), opts)
    sub = subset.Subsetter(opts)
    sub.populate(text=text)
    sub.subset(font)
    subset.save_font(font, str(dst), opts)
    font.close()
    print(f"{dst.name}: {dst.stat().st_size / 1024:.0f} KB")


def main():
    # Noto Sans SC is a variable font: pin it at one weight first. The
    # design's font (Microsoft YaHei UI Regular) is much heavier than Noto
    # 400, so the UI embeds 500 — adjust with CJK_WGHT.
    wght = int(os.environ.get("CJK_WGHT", "500"))
    pinned = HERE / f"NotoSansSC-{wght}.ttf"
    with TTFont(NOTO) as vf:
        instancer.instantiateVariableFont(vf, {"wght": wght}, inplace=True)
        vf.save(pinned)
    subset_font(pinned, HERE / "cjk.ttf", CJK_TEXT + ASCII + SYMBOLS)
    pinned.unlink()

    inter = HERE / "inter" / "extras" / "ttf"
    if inter.exists():
        subset_font(inter / "Inter-Light.ttf", HERE / "num-light.ttf", ASCII + SYMBOLS)
        subset_font(inter / "Inter-Regular.ttf", HERE / "num.ttf", ASCII + SYMBOLS)
    else:
        print("inter/ not found, keeping existing num*.ttf")


if __name__ == "__main__":
    sys.exit(main())
