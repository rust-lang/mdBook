# Rustdoc Includes

## Rustdoc include adds the rest of the file as hidden

```rust
{{#rustdoc_include partially-included-test.rs:6:7 strip_start:4}}
```

## Rustdoc include works with anchors too

```rust
{{#rustdoc_include partially-included-test-with-anchors.rs:function-body-anchor strip_start:4}}
```
