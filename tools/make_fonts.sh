#!/bin/sh
# Make the cut-down fonts in fonts/ from Google Fonts' variable fonts.
#
#   tools/make_fonts.sh DOWNLOADS
#
# DOWNLOADS is a folder holding, fetched from github.com/google/fonts:
#   NotoSansJP[wght].ttf             (ofl/notosansjp/)
#   JosefinSans[wght].ttf            (ofl/josefinsans/)
#   NotoSansHebrew[wdth,wght].ttf    (ofl/notosanshebrew/)
#   NotoSansArabic[wdth,wght].ttf    (ofl/notosansarabic/)
#   NotoSansThai[wdth,wght].ttf      (ofl/notosansthai/)
#   NotoSansDevanagari[wdth,wght].ttf (ofl/notosansdevanagari/)
#   NotoSansSC[wght].ttf             (ofl/notosanssc/)
# A font whose download isn't there is skipped, so one can be remade alone.
# Needs uv (fonttools is run with uvx). Re-run after adding characters
# below that examples or tests use.
set -eu

src=${1:?usage: tools/make_fonts.sh DOWNLOADS}
out=$(cd "$(dirname "$0")/.." && pwd)/fonts
mkdir -p "$out"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# uv's default cache may be on a drive that isn't there.
export UV_CACHE_DIR="$HOME/.cache/uv-local"
unset VIRTUAL_ENV
ft() { uvx --from fonttools fonttools "$@"; }
subset() { uvx --from fonttools pyftsubset "$@" --no-hinting --desubroutinize --layout-features='kern' --name-IDs='*' --name-languages='*'; }
# Writing that's shaped keeps every layout feature: joining, ligatures, marks.
subset_shaped() { uvx --from fonttools pyftsubset "$@" --no-hinting --desubroutinize --layout-features='*' --name-IDs='*' --name-languages='*'; }
have() { [ -f "$src/$1" ] || { echo "skipping $1: not in $src"; return 1; }; }

# Noto Sans JP Bold: ASCII, kana, CJK punctuation, full-width forms, and a
# small set of common kanji (plus every kanji the examples and tests use).
KANJI="寿司東京円日本大阪駅店様税込合計小注文番号京都名古屋札幌福岡時分月年曜火水木金土一二三四五六七八九十百千万人口中出入食飲茶酒肉魚米飯麺牛豚鶏卵天丼定席品数量価格領収書現釣銭会御礼申上下左右前後新特別予約便空港行発着車座内外個点有難味噌汁鮨握巻"
printf '%s' "$KANJI" > "$tmp/kanji.txt"
if have 'NotoSansJP[wght].ttf'; then
ft varLib.instancer "$src/NotoSansJP[wght].ttf" wght=700 -o "$tmp/NotoSansJP-Bold.ttf"
subset "$tmp/NotoSansJP-Bold.ttf" \
  --unicodes='U+0020-007E,U+00A5,U+00D7,U+2026,U+3000-303F,U+3041-3096,U+3099-309F,U+30A0-30FF,U+FF01-FF60,U+FFE5' \
  --text-file="$tmp/kanji.txt" \
  --output-file="$out/NotoSansJP-Bold-subset.ttf"
fi

# Josefin Sans Regular and Bold: Latin, with Vietnamese, renamed Chit Display.
LATIN='U+0020-007E,U+00A0-00FF,U+0102-0103,U+0110-0111,U+0128-0129,U+0131,U+0152-0153,U+0168-0169,U+01A0-01A1,U+01AF-01B0,U+0300-0303,U+0309,U+0323,U+1EA0-1EF9,U+2013-2014,U+2018-201A,U+201C-201E,U+2022,U+2026,U+20AC'
if have 'JosefinSans[wght].ttf'; then
for w in Regular:400 Bold:700; do
  name=${w%%:*}
  wght=${w##*:}
  ft varLib.instancer "$src/JosefinSans[wght].ttf" wght="$wght" -o "$tmp/JosefinSans-$name.ttf"
  subset "$tmp/JosefinSans-$name.ttf" --unicodes="$LATIN" --output-file="$tmp/JosefinSans-$name-subset.ttf"
  # A modified OFL font mustn't keep its Reserved Font Name ("Josefin Sans").
  uv run -q --no-project --with fonttools python "$(dirname "$0")/rename_font.py" \
    "$tmp/JosefinSans-$name-subset.ttf" "$out/ChitDisplay-$name.ttf" "Chit Display" "$name"
done
fi

# Noto Sans Hebrew and Noto Sans Arabic Bold, at normal width: ASCII, the
# whole of their writing (letters, points and marks, presentation forms,
# Persian and Urdu letters, Arabic-Indic digits), the joiners and
# direction marks, general punctuation, and the dotted circle a mark with
# no letter goes on.
COMMON='U+0020-007E,U+00A0,U+00AB,U+00BB,U+00D7,U+200C-200F,U+2010-2027,U+25CC'
if have 'NotoSansHebrew[wdth,wght].ttf'; then
  ft varLib.instancer "$src/NotoSansHebrew[wdth,wght].ttf" wght=700 wdth=100 -o "$tmp/NotoSansHebrew-Bold.ttf"
  subset_shaped "$tmp/NotoSansHebrew-Bold.ttf" --unicodes="$COMMON,U+0591-05F4,U+FB1D-FB4F,U+20AA" \
    --output-file="$out/NotoSansHebrew-Bold-subset.ttf"
fi
if have 'NotoSansArabic[wdth,wght].ttf'; then
  ft varLib.instancer "$src/NotoSansArabic[wdth,wght].ttf" wght=700 wdth=100 -o "$tmp/NotoSansArabic-Bold.ttf"
  subset_shaped "$tmp/NotoSansArabic-Bold.ttf" --unicodes="$COMMON,U+0600-06FF,U+0750-077F,U+08A0-08FF,U+FB50-FDFF,U+FE70-FEFF" \
    --output-file="$out/NotoSansArabic-Bold-subset.ttf"
fi

# Noto Sans Thai and Noto Sans Devanagari Bold, at normal width: ASCII and
# the whole of their writing, with the same joiners, punctuation and dotted
# circle. Thai: the Thai block (letters, vowels and tone marks, digits, ฿).
# Devanagari: the Devanagari block, Devanagari Extended, the Vedic
# extensions and ₹. Every layout feature kept, so conjuncts form and marks
# are placed.
if have 'NotoSansThai[wdth,wght].ttf'; then
  ft varLib.instancer "$src/NotoSansThai[wdth,wght].ttf" wght=700 wdth=100 -o "$tmp/NotoSansThai-Bold.ttf"
  subset_shaped "$tmp/NotoSansThai-Bold.ttf" --unicodes="$COMMON,U+0E01-0E5B" \
    --output-file="$out/NotoSansThai-Bold-subset.ttf"
fi
if have 'NotoSansDevanagari[wdth,wght].ttf'; then
  ft varLib.instancer "$src/NotoSansDevanagari[wdth,wght].ttf" wght=700 wdth=100 -o "$tmp/NotoSansDevanagari-Bold.ttf"
  subset_shaped "$tmp/NotoSansDevanagari-Bold.ttf" --unicodes="$COMMON,U+0900-097F,U+A8E0-A8FF,U+1CD0-1CFF,U+20B9" \
    --output-file="$out/NotoSansDevanagari-Bold-subset.ttf"
fi

# Noto Sans SC Bold (Simplified Chinese): ASCII, CJK punctuation, full-width
# forms, kana, and a small set of common hanzi for receipts and menus (plus
# every hanzi the docs, examples and tests use). Enough for the docs and the
# preview of native double-byte text; a real Chinese receipt needs the full font.
HANZI="中文谢欢迎光临您好请稍等合计总共计应收实收找零现金支付宝微信刷卡单号桌号订单外卖堂食打包小票收据发票日期时间年月日星期一二三四五六七八九十百千万元角分折扣会员积分优惠券数量单价金额品名备注菜牛肉羊猪鸡鸭鱼虾蛋饭面粉米汤粥饺包子馒头豆腐青菜白红烧炒煮蒸炸烤辣甜酸咸茶奶咖啡果汁水酒啤可乐冰热大中小杯份碗盘瓶号谢谢再见欢迎下次光临地址电话营业税价格测试面饭鍋貼飯京寿司東本日味噌汁定食手册编程韩字番注酒駅"
printf '%s' "$HANZI" > "$tmp/hanzi.txt"
if have 'NotoSansSC[wght].ttf'; then
  ft varLib.instancer "$src/NotoSansSC[wght].ttf" wght=700 -o "$tmp/NotoSansSC-Bold.ttf"
  subset "$tmp/NotoSansSC-Bold.ttf" \
    --unicodes='U+0020-007E,U+00A5,U+00B7,U+00D7,U+2026,U+3000-303F,U+3041-3096,U+30A0-30FF,U+FF01-FF60,U+FFE5' \
    --text-file="$tmp/hanzi.txt" \
    --output-file="$out/NotoSansSC-Bold-subset.ttf"
fi

ls -l "$out"
