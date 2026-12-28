# What envai has open, told line by line on stdin: "+group 12" and
# "+folder /tmp/x" once it is, "-group 12" once it is not. The end of stdin is
# the end of envai, however it came: then what is still open is ended and
# removed. In a shell of its own that nobody waits for.
exec 3<&0
(
    nl='
'
    open=$nl
    while IFS= read -r line; do
        what=${line#?}
        case $line in
            +*) open=$open$what$nl ;;
            -*)
                case $open in
                    *"$nl$what$nl"*) open=${open%%"$nl$what$nl"*}$nl${open#*"$nl$what$nl"} ;;
                esac
                ;;
        esac
    done
    each() {
        printf %s "$open" | while IFS= read -r what; do
            case $what in "$1 "*) "$2" "${what#"$1 "}" ;; esac
        done
    }
    end() { kill -KILL "-$1"; }
    # What was just killed may still be writing there.
    remove() { /bin/rm -rf -- "$1" || { /bin/sleep 1; /bin/rm -rf -- "$1"; }; }
    each group end
    each folder remove
) <&3 3<&- &
