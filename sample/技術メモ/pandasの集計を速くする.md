---
種類: 技術メモ
更新: 2026-12-11
タグ: Python, 集計
---

# pandasの集計を速くする

## まず測る
速くする前に、どこが遅いかを確かめる。思っていたところと違うことが多い。

## 効きやすい順
1. 使う列だけを読む（`read_parquet` の `columns`）
2. くり返しの多い文字の列を `category` にする
3. `apply` をやめて、用意された集計を使う

```python
# 1行ずつPythonの関数を呼ぶので、遅い
df.groupby("station")["rides"].apply(lambda s: s.sum())

# 用意された集計を使う
df.groupby("station", observed=True)["rides"].sum()
```

- `category` の列でまとめるときは `observed=True` をつける。つけないと、出てこない組み合わせの行まで作られることがある
