<script lang="ts" module>
  // Sources and licences: ../logos/README.md. As files of their own: names
  // inside one picture cannot clash with those of another.
  const files = {
    apache: new URL('../logos/apache.svg', import.meta.url).href,
    mariadb: new URL('../logos/mariadb.svg', import.meta.url).href,
    mysql: new URL('../logos/mysql.svg', import.meta.url).href,
    nextcloud: new URL('../logos/nextcloud.svg', import.meta.url).href,
    nginx: new URL('../logos/nginx.svg', import.meta.url).href,
    php: new URL('../logos/php.svg', import.meta.url).href,
    postgresql: new URL('../logos/postgresql.svg', import.meta.url).href,
    redis: new URL('../logos/redis.svg', import.meta.url).href,
    sqlite: new URL('../logos/sqlite.svg', import.meta.url).href,
  };
  export type Product = keyof typeof files;
</script>

<script lang="ts">
  let { product }: { product: Product } = $props();
</script>

<!-- The heading next to it says the same in words. -->
<span class="tile" aria-hidden="true"><img src={files[product]} alt="" /></span>

<style>
  /* A light tile keeps the dark originals visible in the dark theme; there it
     is toned down so that it does not glare. */
  .tile {
    flex: none;
    display: inline-grid;
    place-items: center;
    width: 32px;
    height: 32px;
    background: var(--ncm-logo-tile);
    border: 1px solid var(--ncm-logo-edge);
    border-radius: 8px;
  }
  img {
    width: 27px;
    height: 27px;
    object-fit: contain;
  }
</style>
