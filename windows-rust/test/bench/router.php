<?php
// php -S router for the bench: the same routes as site/.htaccess.
$path = (string)parse_url($_SERVER['REQUEST_URI'], PHP_URL_PATH);
$map = ['/' => 'index.php', '/owner' => 'switch.php', '/switch' => 'switch.php', '/security' => 'security.php'];
if (isset($map[$path])) {
    require __DIR__ . '/' . $map[$path];
    return true;
}
if (strpos($path, '/download/') === 0 || is_file(__DIR__ . $path)) {
    return false;   // static file, or a .php the server runs itself
}
http_response_code(404);
echo "not found\n";
return true;
