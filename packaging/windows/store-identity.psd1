# Who offers Nudgeling in the Microsoft Store. The three values are in Partner Center under
# "Product management > Product identity" once the name is reserved; copy them exactly. They are no secrets.
# While they are empty, package-msix.ps1 builds a package with a test identity, which the Store refuses.
@{
    # "Package/Identity/Name", like 12345Somebody.Nudgeling
    IdentityName         = ''
    # "Package/Identity/Publisher", like CN=01234567-89AB-CDEF-0123-456789ABCDEF
    Publisher            = ''
    # "Package/Properties/PublisherDisplayName"
    PublisherDisplayName = ''
}
