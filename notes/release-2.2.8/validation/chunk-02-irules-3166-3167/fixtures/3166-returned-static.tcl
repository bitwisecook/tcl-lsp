when HTTP_REQUEST { set static::counter 1 }
when HTTP_RESPONSE { return {$static::counter} }
